# テストの粒度の点検の実測（2026年12月2日）

[2026年12月2日のテストの粒度の点検](../test-granularity-2026-12-02.md)で、候補の重さを判定するために測った値である。
基準コミットは `164b79fe` であり、作業機（20コア）では教師生成が18並列で動いていて、負荷平均は約18だった。
時間は負荷の影響を受けるので参考値であり、最大常駐メモリは負荷の影響を受けない。

テストを1件ずつ --exact --test-threads=1 で起動し、/usr/bin/time の最大常駐メモリ（MB）と経過秒を測った。対象は minase のlib（1,074件）、minase の実行ファイル（203件）、minase-trainer のlib（141件）。同じ測り方で何もしないテストは約4 MBである。

## 最大常駐メモリが150 MB以上のテスト（多い順）

| MB | 秒 | バイナリ | テスト |
|---|---|---|---|
| 1509 | 12.54 | trainer lib | `nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` |
| 948 | 0.90 | minase bin | `selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism` |
| 884 | 0.49 | minase lib | `search::alphabeta::tests::capture_history::changed_worker_count_uses_decayed_initial_history` |
| 744 | 0.62 | minase bin | `selfplay_gen::output::tests::resume_regenerates_only_the_missing_chunk` |
| 712 | 2.52 | minase lib | `protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads` |
| 695 | 2.13 | minase lib | `protocol::usi::tests::diagnostics::bench_and_perft_preserve_game_settings_and_search_state` |
| 691 | 0.55 | minase bin | `selfplay_gen::output::tests::reassembled_teacher_matches_direct_writer_bytes` |
| 691 | 0.59 | minase lib | `protocol::cecp::tests::move_now_and_queued_commands_complete_in_order` |
| 689 | 3.80 | minase bin | `selfplay_gen::output::tests::rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics` |
| 675 | 0.80 | minase lib | `protocol::usi::tests::draw_value_r1_clears_tables_only_when_an_accepted_value_changes` |
| 660 | 0.53 | minase lib | `search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values` |
| 656 | 3.36 | minase lib | `protocol::usi::tests::diagnostics::bench_repetitions_report_runs_and_median` |
| 641 | 1.04 | minase lib | `protocol::usi::tests::diagnostics::diagnostics_flush_every_line` |
| 640 | 1.95 | minase lib | `protocol::usi::tests::diagnostics::bench_needs_no_setup_and_is_reproducible` |
| 640 | 0.80 | minase lib | `protocol::usi::diagnostics::tests::runtime_failure_returns_its_typed_source` |
| 572 | 0.58 | minase lib | `protocol::usi::tests::ponder_last_move_replacement_matches_replay_and_is_atomic` |
| 552 | 3.57 | minase lib | `diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs` |
| 546 | 1.32 | minase lib | `protocol::usi::tests::history::history_carry_usi_returns_ponder_history_on_hit_and_miss` |
| 545 | 1.12 | minase lib | `protocol::usi::tests::four_thread_byoyomi_usi_returns_legal_bestmove_and_ponder_before_deadline` |
| 539 | 0.20 | minase lib | `protocol::usi::tests::history::history_carry_usi_preserves_rejected_settings_and_unchanged_threads` |
| 473 | 0.47 | minase lib | `search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries` |
| 454 | 0.73 | minase lib | `protocol::cecp::tests::stop_class_commands_discard_the_running_search` |
| 453 | 0.19 | minase lib | `protocol::cecp::tests::an_engine_finishing_move_emits_move_then_result_once` |
| 453 | 0.17 | minase lib | `protocol::cecp::tests::engine_moves_are_emitted_as_move_lines_with_a_legal_payload` |
| 453 | 0.19 | minase lib | `protocol::cecp::tests::usermove_triggers_exactly_one_automatic_reply` |
| 453 | 2.55 | minase lib | `diagnostics::bench::tests::total_node_counts_are_reproducible_across_runs` |
| 452 | 0.81 | minase lib | `protocol::cecp::tests::commands_return_the_documented_response` |
| 451 | 0.13 | minase lib | `protocol::usi::tests::isready_allocates_the_default_transposition_table_before_the_first_go` |
| 451 | 0.50 | minase lib | `protocol::cecp::tests::required_feature_rejections_terminate_the_session` |
| 451 | 1.03 | minase lib | `protocol::cecp::tests::commands_requiring_ruleset_reject_and_allow_later_setup` |
| 451 | 0.44 | minase lib | `protocol::cecp::tests::promotion_suffixes_are_interpreted_on_the_final_leg_only` |
| 451 | 0.19 | minase lib | `protocol::cecp::tests::setboard_takes_two_fields_ignores_extras_and_fails_atomically` |
| 451 | 0.18 | minase lib | `protocol::cecp::tests::result_is_accepted_as_the_external_verdict` |
| 451 | 0.25 | minase lib | `protocol::cecp::tests::article_33_first_ruleset_applies_lishogi_to_the_first_new` |
| 451 | 0.31 | minase lib | `protocol::cecp::tests::time_without_otim_is_rejected_when_search_starts` |
| 451 | 0.35 | minase lib | `protocol::cecp::tests::go_without_search_limits_is_a_tellusererror` |
| 451 | 0.31 | minase lib | `protocol::cecp::tests::illegal_moves_use_the_two_canonical_forms` |
| 451 | 0.34 | minase lib | `protocol::cecp::tests::ruleset_option_latches_until_new_and_rejects_invalid_values` |
| 450 | 0.35 | minase lib | `protocol::cecp::tests::new_and_level_clear_the_stored_opponent_time` |
| 442 | 0.63 | minase lib | `search::alphabeta::tests::network::eval_file_switch_discards_network_table_and_every_history` |
| 437 | 0.30 | minase lib | `protocol::usi::tests::resignation_default_emits_mate_info_then_stop_then_resign_once` |
| 436 | 0.17 | minase lib | `protocol::usi::tests::commands_arriving_during_search_apply_after_bestmove` |
| 435 | 0.18 | minase lib | `search::alphabeta::tests::handle::current_thread_search_matches_the_threaded_single_worker` |
| 435 | 0.30 | minase lib | `protocol::usi::tests::threads_accepts_boundaries_and_rejects_invalid_values` |
| 434 | 0.41 | minase lib | `protocol::usi::tests::ponder_prediction_uses_adopted_pv_and_rejects_illegal_or_finishing_moves` |
| 434 | 0.18 | minase lib | `protocol::usi::tests::multi_worker_search_places_info_immediately_before_one_bestmove` |
| 433 | 0.23 | minase lib | `search::alphabeta::tests::ponder::ponder_sets_mark_after_worker_count_rebuild` |
| 432 | 0.35 | minase lib | `protocol::cecp::tests::cores_accepts_boundaries_and_rejects_invalid_values` |
| 431 | 0.25 | minase lib | `protocol::usi::tests::independent_options_are_validated_and_applied_before_ruleset` |
| 429 | 0.42 | minase bin | `selfplay_gen::output::tests::resume_compares_entire_external_network_files` |
| 407 | 10.56 | trainer lib | `nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget` |
| 402 | 0.09 | minase bin | `usi_random::tests::handshake_declares_ruleset_and_seed_defaults` |
| 387 | 0.42 | minase lib | `search::alphabeta::tests::pruning::razoring_uses_shallow_tt_upper_bound_but_not_lower_bound` |
| 387 | 0.72 | minase lib | `protocol::usi::tests::ponder_held_results_release_once_or_are_discarded` |
| 385 | 0.27 | minase lib | `protocol::usi::tests::ponder_accepts_finite_limits_and_ignores_usi_ponder_option` |
| 384 | 3.13 | minase lib | `protocol::usi::tests::article_31_incremental_and_replaced_positions_match_full_replay` |
| 384 | 0.11 | minase lib | `search::alphabeta::tests::partial::partial_preserves_public_score_and_depth_but_carries_partial_score_and_average` |
| 383 | 0.12 | minase lib | `search::alphabeta::tests::handle::join_returns_the_transposition_table_for_reuse` |
| 382 | 0.14 | minase lib | `protocol::usi::tests::diagnostic_sfen_round_trips_all_position_state` |
| 379 | 0.11 | minase lib | `protocol::usi::tests::search_driver_ignores_stale_events_and_requires_the_matching_searcher` |
| 379 | 0.27 | minase lib | `protocol::cecp::tests::at_at_plays_a_canonical_jitto_or_is_rejected` |
| 363 | 0.71 | trainer lib | `nnue::simple::tests::adam_two_steps_groups_and_clipping` |
| 359 | 0.15 | minase lib | `search::alphabeta::tests::team::multi_worker_teams_finish_once_and_return_the_shared_table` |
| 359 | 0.20 | minase lib | `search::alphabeta::tests::history::history_carry_survives_handle_round_trips_and_ages_once_per_go` |
| 359 | 0.13 | minase lib | `search::alphabeta::tests::team::four_worker_fixed_depth_finishes_at_the_limit_with_a_legal_move` |
| 359 | 0.25 | minase lib | `search::alphabeta::tests::ponder::four_worker_byoyomi_search_and_ponderhit_return_legal_pv_at_deadline` |
| 357 | 0.22 | minase lib | `search::alphabeta::tests::history::history_carry_ages_every_worker_once_before_the_first_iteration` |
| 356 | 0.33 | minase lib | `search::alphabeta::tests::team::four_worker_node_limit_never_exceeds_the_team_budget` |
| 356 | 0.16 | minase lib | `search::alphabeta::tests::handle::immediate_stop_request_finishes_with_a_legal_best_move` |
| 356 | 0.14 | minase lib | `search::alphabeta::tests::team::external_stop_takes_priority_over_the_node_limit` |
| 351 | 1.06 | minase bin | `selfplay_gen::output::tests::dirty_state_rejects_committed_resume_and_rewrites_without_chunks` |
| 350 | 0.11 | minase lib | `search::alphabeta::tests::history::history_carry_workers_update_their_own_table` |
| 330 | 0.33 | minase bin | `selfplay_gen::generate::tests::generation_records_entire_network_file_checksum` |
| 323 | 0.32 | minase lib | `search::alphabeta::tests::ponder::ponder_team_adopts_completed_auxiliary_result_after_main_recheck` |
| 316 | 0.24 | minase lib | `search::alphabeta::tests::team::panicking_worker_stops_and_joins_the_remaining_team_before_propagation` |
| 285 | 0.32 | minase lib | `protocol::usi::tests::diagnostic_evaluation_obeys_structure_order_and_integer_arithmetic` |
| 252 | 0.81 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_two_workers_score_the_path_cycle_ten_times` |
| 251 | 0.09 | minase lib | `search::alphabeta::tests::time::auxiliary_worker_counts_only_the_iterations_it_starts` |
| 250 | 0.11 | minase bin | `selfplay_gen::output::tests::config_mismatch_names_every_changed_field` |
| 249 | 0.13 | minase lib | `search::alphabeta::tests::correction::position_correction_is_shared_between_worker_searchers` |
| 245 | 0.21 | minase bin | `selfplay_gen::play::tests::play_game_is_deterministic_for_same_seed_and_arguments` |
| 244 | 0.21 | minase lib | `search::alphabeta::tests::correction::continuation_correction_initializes_clears_and_is_worker_local` |
| 244 | 3.36 | minase lib | `search::alphabeta::tests::network::both_structures_search_all_bench_positions_to_depth_three` |
| 225 | 0.05 | minase bin | `selfplay_gen::play::tests::adjudication_saves_both_winners_without_the_fifth_move_or_value` |
| 225 | 0.11 | minase bin | `selfplay_gen::play::tests::injection_counts_and_offsets_stay_within_configured_bounds` |
| 223 | 0.12 | minase bin | `selfplay_gen::play::tests::accepted_opening_is_searched_once_even_when_first_move_is_injected` |
| 222 | 0.05 | minase bin | `selfplay_gen::opening::tests::human_opening_is_exact_and_records_start_after_its_original_ply` |
| 221 | 0.82 | minase lib | `protocol::usi::tests::multipv::multipv_natural_stop_and_ponderhit_emit_complete_legal_groups` |
| 221 | 0.05 | minase bin | `selfplay_gen::play::tests::rules_and_ply_limit_precede_evaluation_adjudication` |
| 217 | 0.03 | minase bin | `selfplay_gen::play::tests::search_input_errors_identify_the_game_and_failed_operation` |
| 215 | 0.40 | minase lib | `search::alphabeta::tests::quiesce::quiescence_tt_cutoff_requires_a_zero_window` |
| 214 | 0.17 | minase lib | `search::alphabeta::tests::pruning::capture_futility_prunes_eligible_capture_at_equality` |
| 214 | 0.24 | minase lib | `search::alphabeta::tests::pruning::capture_futility_searches_promoting_checking_and_tt_captures` |
| 214 | 0.08 | minase bin | `selfplay_gen::play::tests::opening_and_regular_search_failures_identify_the_game_and_operation` |
| 214 | 0.04 | minase bin | `usi_random::tests::go_outside_an_active_game_returns_no_bestmove` |
| 214 | 0.10 | minase lib | `search::alphabeta::tests::pruning::futility_searches_checking_captures_and_promotions_after_quiet_tt_move` |
| 214 | 0.15 | minase lib | `search::alphabeta::tests::pruning::continuation_history_pruning_skips_low_quiet_but_searches_checks_and_follow_pv` |
| 214 | 0.39 | minase lib | `search::alphabeta::tests::pruning::capture_futility_applies_to_two_stage_captures_and_sums_both_victims` |
| 214 | 0.03 | minase lib | `search::alphabeta::tests::pruning::see_pruning_skips_losing_quiet_check` |
| 214 | 1.00 | minase lib | `search::alphabeta::tests::pruning::capture_futility_excludes_lmr_depth_eight` |
| 214 | 0.10 | minase lib | `search::alphabeta::tests::pruning::quiet_see_pruning_searches_tt_move` |
| 213 | 0.06 | minase lib | `search::alphabeta::tests::pruning::quiet_see_pruning_skips_losing_non_check` |
| 212 | 0.07 | minase bin | `usi_random::tests::ruleset_delegates_to_the_shared_usi_grammar` |
| 212 | 0.07 | minase bin | `usi_random::tests::identical_seeds_reproduce_identical_outputs` |
| 212 | 0.04 | minase bin | `usi_random::tests::commands_without_ruleset_reject_and_keep_the_session_alive` |
| 212 | 0.02 | minase bin | `usi_random::tests::seed_zero_is_rejected` |
| 210 | 0.27 | minase lib | `protocol::cecp::tests::cecp_white_matches_the_usi_first_player` |
| 207 | 0.05 | minase bin | `usi_random::tests::isready_without_ruleset_fails_without_readyok` |
| 201 | 0.09 | minase lib | `protocol::usi::local::tests::local_options_use_configured_declarations_and_reject_undeclared_options` |
| 201 | 0.69 | minase lib | `search::alphabeta::tests::draw_value::article_31_r1_draw_value_does_not_change_r2_or_r3_search` |
| 201 | 1.09 | minase lib | `protocol::usi::tests::resignation_mate_thresholds_and_winning_scores_use_signed_comparison` |
| 200 | 0.46 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_and_23_do_not_mix_the_forbidden_draw_into_the_best_legal_score` |
| 200 | 0.25 | minase lib | `protocol::usi::tests::resignation_sequential_normal_and_ponderhit_return_resign` |
| 200 | 0.45 | minase lib | `protocol::usi::tests::resignation_material_threshold_includes_equality` |
| 200 | 0.25 | minase lib | `protocol::usi::tests::resignation_held_depth_zero_does_not_resign_on_stop_or_ponderhit` |
| 200 | 0.23 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_is_not_reused_after_only_game_history_changes` |
| 200 | 0.25 | minase lib | `search::alphabeta::tests::ponder::ponder_ignores_time_until_hit_but_obeys_depth_and_nodes` |
| 199 | 0.17 | minase lib | `protocol::usi::local::tests::running_ponder_uses_the_receipt_time_and_continues_the_same_search` |
| 199 | 0.21 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_path_stacks_restore_after_moves_and_interruptions` |
| 199 | 0.54 | minase lib | `protocol::usi::tests::ponder_invalid_hits_and_discard_commands_preserve_lifecycle_contracts` |
| 199 | 0.07 | minase lib | `protocol::usi::local::tests::invalid_host_timestamps_return_typed_errors_without_a_bestmove` |
| 199 | 0.11 | minase lib | `protocol::usi::tests::ponder_sequential_hit_finishes_before_reading_another_command` |
| 199 | 0.19 | minase lib | `search::alphabeta::tests::pruning::razoring_only_applies_to_all_nodes` |
| 199 | 0.13 | minase lib | `search::alphabeta::tests::quiesce::quiescence_tt_cutoff_uses_mate_but_not_repetition_band_values` |
| 199 | 0.28 | minase lib | `search::alphabeta::tests::pruning::razoring_uses_a_strict_boundary_without_a_depth_limit` |
| 199 | 0.05 | minase lib | `protocol::usi::local::tests::held_ponder_releases_a_single_result_on_stop_or_ponderhit` |
| 199 | 0.07 | minase lib | `protocol::usi::local::tests::go_allocates_the_configured_default_without_isready` |
| 199 | 0.19 | minase lib | `protocol::cecp::tests::oversized_memory_is_rejected_and_the_session_continues` |
| 199 | 0.14 | minase lib | `search::alphabeta::tests::pruning::seek_mate_disables_razoring` |
| 199 | 0.05 | minase lib | `protocol::usi::local::tests::duplicate_go_is_rejected_without_interrupting_the_first_search` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::tt::negamax_pv_flag_respects_missing_parent_and_fail_high` |
| 199 | 0.74 | minase lib | `protocol::usi::tests::multipv::multipv_rejects_bad_values_and_preserves_the_previous_setting` |
| 199 | 0.14 | minase lib | `search::alphabeta::tests::tt::negamax_fail_low_inherits_parent_pv_flag` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::correction::correction_negamax_score_boundaries_tt_cutoffs_and_interruption` |
| 199 | 1.22 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_and_23_forbidden_tt_killer_and_quiet_moves_do_not_consume_ranks_or_nodes` |
| 199 | 0.07 | minase lib | `search::alphabeta::tests::tt::zero_window_tt_child_probe_uses_child_ply_and_checks_upper_bound` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_protection_leaves_draw_reuse_as_a_known_approximation` |
| 199 | 0.42 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_windows_disable_reverse_futility_and_razoring` |
| 199 | 0.13 | minase lib | `search::alphabeta::tests::time::deadline_searches_start_iterations_before_the_deadline` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::negamax::iir_preserves_depth_below_three` |
| 199 | 0.24 | minase lib | `search::alphabeta::tests::null_move::null_move_requires_beta_floor_material_and_non_null_predecessor` |
| 199 | 0.38 | minase lib | `search::alphabeta::tests::pruning::reverse_futility_validates_tt_move_and_excludes_tt_pv` |
| 199 | 0.07 | minase lib | `protocol::usi::local::tests::quit_discards_the_search_and_leaves_later_mailbox_lines_unread` |
| 199 | 0.07 | minase lib | `protocol::usi::local::tests::nonzero_poll_interval_uses_the_elapsed_clock_time` |
| 199 | 0.14 | minase lib | `search::alphabeta::tests::capture_history::capture_history_excludes_see_pruned_captures_and_quiet_tt_move` |
| 199 | 0.07 | minase lib | `search::alphabeta::tests::pruning::seek_mate_limits_reverse_futility_to_depth_five` |
| 199 | 0.05 | minase lib | `protocol::usi::local::tests::timed_go_counts_time_spent_waiting_in_the_mailbox` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::history::quiet_history_excludes_pruned_quiets_on_promotion_cutoff` |
| 199 | 0.36 | minase lib | `protocol::usi::local::tests::gameover_discards_running_or_held_results_before_readyok` |
| 199 | 0.06 | minase lib | `protocol::usi::local::tests::stop_returns_bestmove_before_taking_gameover_and_isready` |
| 199 | 0.92 | minase lib | `search::alphabeta::tests::draw_value::article_31_r1_draw_value_signs_path_cycles_from_both_root_colors` |
| 199 | 3.45 | minase lib | `search::alphabeta::tests::partial::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches` |
| 199 | 0.12 | minase lib | `search::alphabeta::tests::late_move::late_move_pruning_searches_safe_quiets_after_losing_tt_move` |
| 199 | 0.08 | minase lib | `protocol::usi::tests::draw_value_r1_default_search_is_deterministic_across_new_games` |
| 199 | 0.17 | minase lib | `search::alphabeta::tests::negamax::early_killer_cutoff_skips_losing_capture_only_in_eligible_nodes` |
| 199 | 0.11 | minase lib | `protocol::usi::tests::hash_rejects_invalid_sizes_and_resizes_without_changing_the_game` |
| 199 | 0.19 | minase lib | `search::alphabeta::tests::null_move::null_move_runs_at_depths_one_and_two_and_respects_nmp_min_ply` |
| 199 | 0.27 | minase lib | `search::alphabeta::tests::negamax::article_31_r1_null_moves_restore_repetition_scope_after_completion_or_interruption` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::pruning::reverse_futility_uses_shallow_tt_lower_bound_but_not_upper_bound` |
| 199 | 0.52 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_windows_disable_futility_and_late_move_pruning` |
| 199 | 0.08 | minase lib | `protocol::usi::tests::nn_diagnostics::nn_fixture_write_failure_keeps_path_and_source_and_ends_session` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::negamax::iir_preserves_depth_when_tt_has_a_move` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::capture_history::capture_history_excludes_capture_futility_pruned_capture` |
| 199 | 0.18 | minase lib | `search::alphabeta::tests::pruning::futility_prunes_pv_quiets_without_false_mate_except_on_follow_pv` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::completed_root_subtrees_order_the_next_iteration` |
| 199 | 0.55 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::pruning::see_pruning_searches_safe_capture_after_losing_tt_move` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::correction::correction_negamax_update_conditions` |
| 199 | 0.32 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_negamax_ignores_every_bound_but_searches_tt_move_first` |
| 199 | 0.12 | minase lib | `search::alphabeta::tests::negamax::lmr_search_move_researches_at_adjusted_depth` |
| 199 | 0.02 | minase lib | `search::alphabeta::tests::negamax::cutoff_counts_accumulate_at_cutoff_ply` |
| 199 | 0.20 | minase lib | `search::alphabeta::tests::tt::zero_window_tt_cutoff_checks_child_from_depth_seven` |
| 199 | 0.20 | minase lib | `search::alphabeta::tests::negamax::iir_respects_node_type_and_follow_pv` |
| 199 | 0.05 | minase lib | `protocol::usi::local::tests::infinite_stop_emits_bestmove_before_deferred_isready` |
| 199 | 0.15 | minase lib | `protocol::usi::tests::go_depth_returns_a_deterministic_legal_bestmove_without_applying_it` |
| 199 | 0.15 | minase lib | `search::alphabeta::tests::pruning::razoring_does_not_run_when_a_royal_is_attacked` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::best_move_change_count_includes_each_aspiration_retry_and_is_taken_once` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::tt::negamax_inherits_parent_pv_flag_when_score_equals_alpha` |
| 199 | 0.26 | minase lib | `search::alphabeta::tests::pruning::reverse_futility_exclusions_search_children` |
| 199 | 0.55 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_and_23_skip_repetitions_of_start_history_and_path` |
| 199 | 0.27 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_beta_disables_null_move` |
| 199 | 0.20 | minase lib | `search::alphabeta::tests::quiesce::quiescence_max_ply_does_not_probe_or_store` |
| 199 | 0.09 | minase lib | `search::alphabeta::tests::negamax::iir_tt_cutoff_uses_requested_depth_before_reduction` |
| 199 | 0.09 | minase lib | `protocol::usi::local::tests::running_ponder_stops_at_the_first_clock_check` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::iteration_sets_seek_mate_from_previous_score_before_window_research` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::negamax::iir_reduces_depth_when_tt_entry_has_no_move` |
| 199 | 0.10 | minase lib | `search::alphabeta::tests::pruning::futility_searches_safe_quiets_after_losing_tt_move` |
| 199 | 0.04 | minase lib | `search::alphabeta::tests::scoring::article_23_2_opponent_with_no_legal_moves_scores_mate_minus_one_ply` |
| 199 | 0.09 | minase lib | `search::alphabeta::tests::late_move::late_move_skipping_preserves_final_move_count` |
| 199 | 0.19 | minase lib | `search::alphabeta::tests::root::best_move_change_count_excludes_the_first_and_non_improving_root_moves` |
| 199 | 0.12 | minase lib | `protocol::usi::tests::resignation_preserves_position_moves_and_gameover_lifecycle` |
| 199 | 0.07 | minase lib | `search::alphabeta::tests::null_move::verification_restores_same_ply_state_before_propagating_interruption` |
| 199 | 0.31 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_all_forbidden_moves_lose_in_the_repetition_band` |
| 199 | 0.47 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r3_and_23_count_root_once_and_allow_only_second_and_third_occurrences` |
| 199 | 0.34 | minase lib | `search::alphabeta::tests::negamax::follow_pv_requires_parent_and_matching_move_at_same_ply` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::iteration_snapshots_previous_pv_before_window_research` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::tt::null_move_child_inherits_parent_pv_flag_on_fail_low` |
| 199 | 0.18 | minase lib | `search::alphabeta::tests::root::aspiration_researches_scores_equal_to_either_edge` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::negamax::null_move_two_jittos_repeat_post_null_position` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::tt::negamax_pv_node_stores_pv_flag` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::ponder::scaled_ponder_budget_reaches_the_in_iteration_hit_recheck` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::history_forms::pv_alpha_improvement_updates_history_without_killer` |
| 199 | 0.32 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_quiesce_ignores_every_bound_but_searches_tt_capture_first` |
| 199 | 0.09 | minase lib | `search::alphabeta::tests::pruning::capture_futility_searches_last_royal_capture_after_quiet_tt_move` |
| 199 | 0.34 | minase lib | `search::alphabeta::tests::path_state::quiescence_updates_keys_and_records_for_igui_double_capture_and_promotion` |
| 199 | 0.16 | minase lib | `search::alphabeta::tests::null_move::null_move_requires_cut_node_safe_window_and_unattacked_royal` |
| 199 | 0.11 | minase lib | `search::alphabeta::tests::multipv::multipv_secondary_search_preserves_root_records_and_change_count` |
| 199 | 0.39 | minase lib | `protocol::usi::tests::multipv::multipv_accepts_bounds_and_restores_single_pv_output` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::capture_history::capture_history_changes_picker_but_preserves_root_and_tt_order` |
| 199 | 0.19 | minase lib | `protocol::usi::tests::ponder_channel_withholds_completed_result_until_hit` |
| 199 | 0.04 | minase lib | `search::alphabeta::tests::negamax::depth_zero_tt_score_does_not_cut_off_depth_one_negamax` |
| 199 | 0.10 | minase lib | `search::alphabeta::tests::improving::futility_pruning_is_independent_of_improving` |
| 199 | 0.10 | minase lib | `search::alphabeta::tests::history_forms::negamax_and_root_record_stat_score_before_searching_each_move` |
| 199 | 0.07 | minase lib | `search::alphabeta::tests::qsearch_exemptions::qsearch_see_threshold_exempts_recapture_promotion_and_check` |
| 199 | 0.11 | minase lib | `search::alphabeta::tests::handle::search_apis_use_the_supplied_nnue` |
| 199 | 0.08 | minase lib | `search::alphabeta::tests::pruning::reverse_futility_returns_weighted_value_at_margin_after_storing_static_eval` |
| 199 | 0.84 | minase lib | `search::alphabeta::tests::draw_value::article_31_r1_draw_value_signs_history_cycles_from_both_root_colors` |
| 199 | 0.11 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_deep_mate_corrected_into_band_is_not_a_tt_cutoff` |
| 199 | 0.07 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_attacking_cycle_does_not_match_before_null_move` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::root_keeps_iteration_depth_and_stores_window_depth` |
| 199 | 0.32 | minase lib | `search::alphabeta::tests::partial::hard_interruption_before_previous_best_and_in_research_has_no_partial` |
| 199 | 0.06 | minase lib | `search::alphabeta::tests::root::iteration_applies_decayed_recovery_to_the_first_window_depth` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::path_state::quiescence_restores_path_stacks_after_completion` |
| 199 | 0.24 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_protection_keeps_mate_tt_cutoffs` |
| 199 | 0.09 | minase lib | `protocol::usi::tests::go_infinite_withholds_bestmove_until_stop` |
| 199 | 0.16 | minase lib | `search::alphabeta::tests::quiesce::quiescence_applies_see_threshold_then_floor_with_fixed_bounds` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_computes_tt_static_eval_parent_before_descending` |
| 199 | 0.14 | minase lib | `search::alphabeta::tests::root::iteration_uses_full_window_without_a_previous_best_average` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::null_move::root_rejects_active_null_move_verification_state` |
| 199 | 0.05 | minase lib | `search::alphabeta::tests::tt::root_stores_pv_flag` |
| 198 | 0.21 | minase lib | `search::alphabeta::tests::qsearch_exemptions::qsearch_see_floor_still_prunes_each_exemption_kind` |
| 198 | 0.11 | minase lib | `protocol::usi::tests::resignation_running_stop_returns_resign_for_ponder_search` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::qsearch_exemptions::qsearch_delta_pruning_exempts_recapture_promotion_and_check` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::correction::correction_root_updates_only_after_completed_search` |
| 198 | 0.23 | minase lib | `search::alphabeta::tests::negamax::extended_depth_is_capped_before_tt_probe` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::pruning::reverse_futility_preserves_tt_cutoff_priority` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::multipv::multipv_secondary_root_does_not_count_a_later_winning_move` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::correction::correction_search_move_and_null_move_propagate_position_keys` |
| 198 | 0.26 | minase lib | `protocol::usi::tests::resignation_running_ponderhit_continues_until_the_adopted_result` |
| 198 | 0.15 | minase lib | `search::alphabeta::tests::multipv::multipv_progress_contains_distinct_ranked_candidates_at_one_depth` |
| 198 | 0.14 | minase lib | `search::alphabeta::tests::tt::quiescence_preserves_hit_pv_flag_without_changing_ply_flags` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::tt::illegal_transposition_table_move_is_ignored_at_the_root` |
| 198 | 0.14 | minase lib | `protocol::usi::tests::resignation_option_accepts_bounds_and_rejects_invalid_values_without_changing_it` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::negamax::nested_null_move_restores_outer_repetition_scope` |
| 198 | 0.14 | minase lib | `search::alphabeta::tests::tt::zero_window_tt_cutoff_skips_child_check_without_legal_move_or_with_mate` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::quiesce::quiescence_stores_depth_zero_and_reuses_it_on_revisit` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::ponder::ponder_aspiration_research_preserves_iteration_start_and_stability` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::root::completed_fail_high_keeps_iteration_depth_and_sets_recovery` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::root::root_research_keeps_completed_counts_and_accumulates_each_move` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::quiet_ordering::cached_quiet_scores_preserve_reference_order_with_all_history_terms` |
| 198 | 0.18 | minase lib | `search::alphabeta::tests::multipv::multipv_interruption_discards_the_entire_incomplete_iteration` |
| 198 | 0.03 | minase lib | `search::alphabeta::tests::qsearch_move_limit::qsearch_limit_null_move_clears_previous_destination` |
| 198 | 0.17 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_snapshot_selects_the_rule_and_r2_r3_keep_draws` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiet_ordering::move_picker_reads_butterfly_pawn_and_all_available_continuations` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::root::interrupted_root_iteration_discards_only_current_counts` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::time::next_iteration_gate_stops_main_worker_with_a_legal_best_move` |
| 198 | 0.13 | minase lib | `search::alphabeta::tests::correction::continuation_correction_updates_shared_sentinel_element_in_context_order` |
| 198 | 0.03 | minase lib | `search::alphabeta::tests::negamax::cutoff_counts_reset_two_plies_ahead_before_tt_probe` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_post_search_fail_high_blends_return_and_stored_value` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::null_move::root_resets_child_nmp_count_on_every_window_search` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::time::iteration_boundary_rereads_the_clock_after_progress` |
| 198 | 0.03 | minase lib | `search::alphabeta::tests::qsearch_move_limit::qsearch_limit_quiet_move_records_previous_destination` |
| 198 | 0.15 | minase lib | `search::alphabeta::tests::root::root_window_classifies_bounds_and_cuts_off_remaining_moves` |
| 198 | 0.04 | minase lib | `search::alphabeta::tests::negamax::extended_search_stops_at_max_ply` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::handle::progress_depths_start_at_one_and_increase_by_one` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::negamax::negamax_does_not_store_static_eval_only_on_a_tt_hit` |
| 198 | 0.13 | minase lib | `protocol::usi::tests::multipv::multipv_changes_preserve_tables_and_take_effect_after_the_current_search` |
| 198 | 0.33 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r3_and_23_add_occurrences_across_history_and_path` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::root::fail_low_only_keeps_the_decayed_recovery` |
| 198 | 0.41 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_history_attack_counts_cover_exactly_the_history_part` |
| 198 | 10.35 | minase lib | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_matches_eager_update_once_per_move_across_rules` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_tt_static_eval_when_stand_pat_cuts_off` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::ponder::byoyomi_period_skips_ponder_recheck_but_keeps_hard_limit` |
| 198 | 1.77 | minase lib | `search::alphabeta::tests::draw_value::article_31_r1_draw_value_keeps_repetition_win_and_loss_in_their_band` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::path_state::searcher_initializes_and_propagates_pawn_keys` |
| 198 | 0.12 | minase lib | `protocol::usi::tests::resignation_depth_zero_returns_a_legal_move_without_search_info` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_normal_exit_stores_a_lower_bound_on_fail_high` |
| 198 | 0.44 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_path_cycle_scores_the_sole_attackers_loss_from_either_side` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::root::root_move_stats_accumulate_by_move_across_window_research` |
| 198 | 1.08 | minase lib | `search::alphabeta::tests::repetition_band::r1_repetition_band_scores_do_not_update_correction_history` |
| 198 | 0.42 | minase lib | `search::alphabeta::tests::quiesce::quiescence_tt_value_replaces_stand_pat_only_for_the_matching_bound_direction` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_replay_includes_null_moves_before_the_cycle` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::handle::node_limit_stops_the_search_with_a_legal_best_move` |
| 198 | 0.22 | minase lib | `search::alphabeta::tests::repetition_tree::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary` |
| 198 | 0.24 | minase lib | `protocol::cecp::tests::go_adopts_the_current_side_and_rejects_out_of_game_states` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::history_forms::post_lmr_continuation_bonus_requires_alpha_improvement` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::root::root_node_order_preserves_ties_missing_moves_and_the_preferred_first_move` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_see_threshold_pruned_capture_raises_best` |
| 198 | 0.16 | minase lib | `search::alphabeta::tests::quiesce::quiescence_records_bounds_and_no_move_by_exit_path` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_cycle_to_post_null_position_starts_after_the_null_move` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_current_quiet_move_breaks_the_attack_sequence` |
| 198 | 0.14 | minase lib | `protocol::usi::tests::resignation_option_changes_wait_until_running_result_is_released` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::null_move::verification_restores_same_ply_state_after_completed_failure` |
| 198 | 0.30 | minase lib | `search::alphabeta::tests::history_forms::tt_cutoff_history_updates_obey_move_and_parent_conditions` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::negamax::root_resets_cutoff_counts_and_records_iteration_depth` |
| 198 | 0.26 | minase lib | `search::alphabeta::tests::ponder::ponder_long_iteration_stops_on_hit_without_spending_hard_budget` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::history_forms::continuation_and_quiet_history_updates_match_numeric_examples` |
| 198 | 0.09 | minase lib | `protocol::usi::tests::diagnostics_queued_during_search_follow_bestmove` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::negamax::null_move_child_never_follows_pv` |
| 198 | 0.16 | minase lib | `search::alphabeta::tests::history_forms::previous_quiet_updates_skip_root_null_and_capture` |
| 198 | 0.13 | minase lib | `search::alphabeta::tests::negamax::jitto_repetition_without_null_move_uses_history_and_path` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::correction::continuation_correction_shares_rotated_contexts_and_uses_the_resulting_previous_piece` |
| 198 | 0.21 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_p2_waiting_rights_do_not_hide_a_repetition` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::correction::continuation_correction_missing_previous_move_uses_constant_and_skips_update` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::root::root_fail_low_keeps_the_best_bound_move_for_research` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::quiesce::quiescence_stand_pat_cutoff_stores_static_eval_without_a_search_value` |
| 198 | 0.80 | minase lib | `search::alphabeta::tests::repetition_tree::repetition_filter_matches_linear_scan_on_random_game_positions` |
| 198 | 0.12 | minase lib | `protocol::usi::tests::failed_position_blocks_go_until_a_valid_position_recovers` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::root::root_stores_static_eval_only_on_a_tt_miss` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::negamax::negamax_stores_static_eval_only_on_a_tt_miss` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::root::aspiration_retry_interruption_keeps_fail_high_bound` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_nearest_occurrence_excludes_an_earlier_quiet_move` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::negamax::null_move_jitto_does_not_repeat_pre_null_position` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::history_forms::continuation_history_distinguishes_contexts_and_uses_the_pre_move_kind` |
| 198 | 0.64 | minase lib | `search::alphabeta::tests::partial::partial_root_order_moves_only_previous_best_ahead_of_existing_order` |
| 198 | 0.08 | minase lib | `search::alphabeta::tests::ponder::scaled_ponder_budget_reaches_the_post_hit_iteration_boundary` |
| 198 | 0.25 | minase lib | `search::alphabeta::tests::handle::search_with_node_limit_is_deterministic` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::time::increase_depth_uses_the_refreshed_iteration_boundary_time` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_without_captures_stores_stand_pat` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::null_move::prior_nmp_fail_high_accumulates_and_child_slot_resets_on_node_entry` |
| 198 | 0.17 | minase lib | `search::alphabeta::tests::quiesce::quiescence_mate_score_round_trips_through_the_tt` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::quiesce::quiescence_tt_replacement_at_beta_returns_before_candidates` |
| 198 | 0.04 | minase lib | `search::alphabeta::tests::history_forms::continuation_history_skips_missing_contexts_and_null_moves_independently` |
| 198 | 0.39 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_search_prohibitions_equal_referee_prohibitions` |
| 198 | 0.27 | minase lib | `search::alphabeta::tests::history_forms::refutation_penalty_requires_previous_node_move_count` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_uses_static_eval_from_a_value_less_tt_entry` |
| 198 | 0.08 | minase lib | `search::alphabeta::tests::ponder::completed_ponder_iteration_clears_mate_stop_before_hit` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::improving::improving_compares_stored_evaluations_across_null_moves` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::correction::correction_update_applies_one_observation_to_all_five_tables` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::quiesce::quiescence_delta_pruning_uses_stand_pat_before_tt_replacement` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::tt::idle_resize_applies_and_later_searches_complete` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::quiesce::quiescence_stand_pat_cutoff_does_not_store_on_a_tt_hit` |
| 198 | 0.04 | minase lib | `search::alphabeta::tests::pruning::lmr_check_value_is_present_only_when_seeking_mate` |
| 198 | 0.13 | minase lib | `search::alphabeta::tests::correction::correction_histories_survive_the_next_search_team_start` |
| 198 | 0.09 | minase lib | `search::alphabeta::tests::ponder::ponder_rechecks_pre_hit_iterations_once_and_checks_hard_first` |
| 198 | 0.21 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_null_move_counts_only_the_latest_subtree` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::repetition_prohibition::articles_31_r1_r2_and_23_keep_r1_keys_and_history_equal_to_search_keys` |
| 198 | 0.19 | minase lib | `protocol::usi::tests::multipv::multipv_finished_prints_all_lines_only_when_the_selected_worker_is_deeper` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::root::interrupted_root_search_does_not_record_the_interrupted_move_or_update_history` |
| 198 | 0.10 | minase lib | `search::alphabeta::tests::quiesce::quiescence_does_not_raise_best_to_repetition_band` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::quiesce::quiescence_delta_pruning_uses_alpha_raised_by_an_earlier_capture` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::history_forms::history_form_limits_and_stat_score_numeric_examples` |
| 198 | 0.15 | minase lib | `protocol::usi::tests::diagnostics::perft_queued_during_search_follows_bestmove` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::pruning::razoring_reuses_the_tt_upper_bound_in_zero_window_quiescence` |
| 198 | 0.08 | minase lib | `search::alphabeta::tests::history_forms::fail_low_updates_recorded_capture_history` |
| 198 | 0.07 | minase lib | `search::alphabeta::tests::root::aspiration_interruption_preserves_the_last_completed_iteration` |
| 198 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_delta_pruned_low_value_capture_raises_and_stores_best` |
| 198 | 0.12 | minase lib | `search::alphabeta::tests::root_repetition::article_31_r1_root_candidates_keep_only_the_repetition_winning_move` |
| 198 | 0.05 | minase lib | `search::alphabeta::tests::handle::infinite_limits_stop_only_on_external_request` |
| 198 | 0.11 | minase lib | `search::alphabeta::tests::root_repetition::article_31_r1_root_candidates_keep_all_moves_when_every_move_loses` |
| 197 | 0.48 | minase lib | `protocol::usi::tests::diagnostics_frame_success_and_reject_uncommitted_positions` |
| 197 | 0.07 | minase lib | `search::alphabeta::tests::quiesce::quiescence_avoids_a_losing_rook_for_pawn_capture` |
| 197 | 0.05 | minase lib | `search::alphabeta::tests::tt::repetition_draw_values_are_not_stored_in_the_table` |
| 197 | 0.10 | minase lib | `search::alphabeta::tests::time::movetime_search_respects_the_hard_limit_and_returns_a_legal_move` |
| 197 | 0.11 | minase lib | `protocol::usi::tests::commands_requiring_ruleset_reject_before_their_own_checks_and_continue` |
| 197 | 0.06 | minase lib | `search::alphabeta::tests::time::increase_depth_state_resets_and_preserves_main_progress_depths` |
| 197 | 0.13 | minase lib | `search::alphabeta::tests::multipv::multipv_two_royal_captures_precede_an_ordinary_line` |
| 197 | 0.12 | minase lib | `search::alphabeta::tests::repetition_tree::article_31_r1_search_can_switch_to_a_quiet_move_inside_the_tree` |
| 197 | 0.10 | minase lib | `search::alphabeta::tests::scoring::article_21_1_without_history_the_repetition_fixture_scores_a_mate_band_loss` |
| 197 | 0.09 | minase lib | `search::alphabeta::tests::ponder::ponderhit_records_only_the_first_notification_even_before_worker_start` |
| 197 | 0.06 | minase lib | `search::alphabeta::tests::scoring::article_14_5_free_lion_capture_is_preferred_without_entering_the_mate_band` |
| 197 | 0.11 | minase lib | `search::alphabeta::tests::draw_value::article_31_r1_negative_draw_value_selects_a_quiet_move_over_a_history_draw` |
| 197 | 0.09 | minase lib | `search::alphabeta::tests::scoring::article_21_1_depth_one_capture_of_the_last_royal_scores_mate` |
| 197 | 0.06 | minase lib | `search::alphabeta::tests::scoring::article_21_5_lion_double_capture_of_both_royals_scores_mate` |
| 197 | 0.05 | minase lib | `search::alphabeta::tests::scoring::article_20_3_capture_of_the_first_of_two_royals_scores_as_material_gain` |
| 197 | 0.17 | minase lib | `search::alphabeta::tests::ponder::ponder_mate_stop_waits_for_hit_and_stops_before_the_next_iteration` |
| 197 | 0.06 | minase lib | `search::alphabeta::tests::quiesce::quiescence_without_captures_matches_static_evaluation` |
| 197 | 0.24 | minase lib | `protocol::usi::tests::diagnostics::perft_uses_active_move_rules_until_the_next_game` |
| 197 | 0.05 | minase lib | `search::alphabeta::tests::ponder::ponder_hit_before_worker_start_obeys_the_iteration_start_budget` |
| 197 | 5.86 | minase lib | `protocol::usi::tests::diagnostics::invalid_diagnostic_arguments_leave_the_session_running` |
| 197 | 0.22 | minase lib | `protocol::usi::tests::startpos_is_read_as_the_chu_shogi_initial_position` |
| 197 | 0.33 | minase lib | `protocol::usi::tests::commands_return_the_documented_response` |
| 197 | 0.62 | minase lib | `protocol::usi::tests::invalid_positions_are_rejected_atomically` |
| 197 | 0.16 | minase lib | `protocol::usi::tests::state_lifecycle_spans_finished_and_next_game_rules` |
| 197 | 0.17 | minase lib | `protocol::usi::tests::diagnostic_table_lists_legal_children_and_no_finished_children` |
| 197 | 0.12 | minase lib | `search::alphabeta::tests::root_repetition::article_31_r1_search_avoids_the_unfiltered_repetition_losing_move` |
| 196 | 0.20 | minase lib | `protocol::usi::tests::nn_diagnostics::random_play_uses_last_accepted_rules_without_changing_the_current_game` |
| 196 | 0.11 | minase lib | `protocol::usi::tests::nn_diagnostics::random_play_reports_three_games_and_reproduces_each_game` |
| 196 | 0.07 | minase lib | `search::alphabeta::tests::history::clock_with_movetime_records_neutral_time_reduction` |
| 196 | 0.12 | minase lib | `search::alphabeta::tests::time::mate_early_stop_stops_a_timed_search_inside_the_budget` |
| 196 | 0.17 | minase lib | `protocol::usi::tests::moves_requires_an_active_game` |
| 196 | 0.06 | minase lib | `search::alphabeta::tests::history::previous_search_records_the_adopted_main_worker_result` |
| 196 | 0.10 | minase lib | `search::alphabeta::tests::history::scaled_search_records_the_last_main_time_reduction` |
| 196 | 0.17 | minase lib | `protocol::usi::tests::diagnostic_board_shows_promoted_kinds_and_owners` |
| 196 | 0.09 | minase lib | `protocol::usi::tests::royal_capture_finishes_silently_and_state_reports_the_verdict` |
| 196 | 0.17 | minase lib | `protocol::usi::tests::article_33_presets_expand_to_code_lists` |
| 196 | 0.08 | minase lib | `protocol::usi::tests::diagnostics::perft_requires_an_active_or_finished_game` |
| 196 | 0.13 | minase lib | `protocol::cecp::tests::force_applies_both_sides_without_replies` |
| 196 | 0.07 | minase lib | `protocol::usi::tests::mcts_options::model_option_is_mcts_only_and_requires_a_value` |
| 196 | 0.31 | minase lib | `protocol::usi::tests::article_33_first_ruleset_sets_current_rules_and_later_values_wait_for_next_game` |
| 196 | 0.12 | minase lib | `protocol::cecp::tests::variant_accepts_only_exact_chu` |
| 196 | 0.12 | minase lib | `protocol::usi::tests::diagnostic_startpos_board_matches_rules` |
| 196 | 0.15 | minase lib | `protocol::usi::tests::diagnostics::perft_matches_moves_and_divide_sums_and_preserves_state` |
| 196 | 0.14 | minase lib | `protocol::usi::tests::diagnostics::perft_zero_counts_the_root_and_emits_no_depth_lines` |
| 196 | 0.10 | minase lib | `protocol::usi::tests::diagnostics::parse_position_accepts_basic_and_extended_and_rejects_invalid_state` |
| 196 | 0.14 | minase lib | `protocol::usi::tests::diagnostics::perft_counts_a_finished_game_without_adjudication` |
| 196 | 0.10 | minase lib | `protocol::usi::tests::moves_returns_the_legal_move_set_as_one_line` |
| 196 | 0.11 | minase lib | `protocol::usi::tests::normal_build_does_not_expose_tuning_options` |
| 196 | 0.11 | minase lib | `protocol::usi::tests::ruleset_changes_latch_until_the_next_game` |
| 196 | 0.11 | minase lib | `search::alphabeta::tests::history::previous_search_is_cleared_when_every_worker_stops_at_depth_zero` |
| 196 | 0.10 | minase lib | `protocol::usi::tests::diagnostic_tt_formats_current_entry_fields` |
| 196 | 0.50 | minase lib | `protocol::usi::tests::article_33_invalid_first_ruleset_keeps_the_session_unset` |
| 196 | 0.20 | minase lib | `diagnostics::nn_fixture::tests::generated_jsonl_matches_checked_in_fixture` |
| 196 | 0.13 | minase lib | `protocol::usi::tests::diagnostics::mcts_bench_rejections_are_single_errors_without_end` |
| 196 | 0.12 | minase lib | `search::alphabeta::tests::ordering::early_killers_leave_ineligible_nodes_and_tt_duplicates_in_reference_order` |
| 196 | 0.04 | minase lib | `search::alphabeta::tests::ordering::article_30_killers_preserve_forced_and_deferred_promotions` |
| 196 | 0.10 | minase lib | `search::alphabeta::tests::ordering::articles_14_15_16_killers_preserve_lion_capture_exceptions` |
| 196 | 0.23 | minase lib | `protocol::usi::tests::isready_without_ruleset_fails_with_typed_source` |
| 195 | 0.05 | minase lib | `search::alphabeta::tests::ordering::article_12_killers_distinguish_jitto_and_mid_capture` |
| 195 | 0.16 | minase lib | `protocol::usi::local::tests::polling_after_a_stop_decision_leaves_the_mailbox_unread` |
| 195 | 0.13 | minase lib | `search::alphabeta::tests::ordering::limited_quiet_picker_preserves_original_ordinals_and_promotions` |
| 195 | 0.07 | minase lib | `protocol::usi::tests::handshake_declares_ruleset_before_variant_and_ends_with_usiok` |
| 195 | 0.06 | minase lib | `search::alphabeta::tests::ordering::staged_picker_matches_reference_sequence_with_changing_history` |
| 195 | 0.04 | minase lib | `protocol::usi::tests::mcts_options::verbose_movestats_handshake_and_check_values` |
| 195 | 0.09 | minase lib | `search::alphabeta::tests::ordering::early_killers_leave_non_losing_or_absent_captures_in_reference_order` |
| 195 | 0.12 | minase lib | `search::alphabeta::tests::ordering::early_killers_preserve_capture_order_and_return_every_legal_move_once` |
| 195 | 0.06 | minase lib | `search::alphabeta::tests::ordering::staged_picker_shares_tt_legality_and_capture_classification` |
| 195 | 0.09 | minase lib | `search::alphabeta::tests::captures::main_picker_captures_match_stable_reference_for_all_rules` |
| 195 | 0.09 | minase lib | `search::alphabeta::tests::ordering::early_killers_do_not_precede_last_royal_capture` |
| 195 | 0.05 | minase lib | `search::alphabeta::tests::limits::synchronous_search_rejects_infinite_limits_without_panicking` |
| 194 | 0.17 | minase lib | `protocol::usi::tests::resignation_uses_adopted_score_without_repeating_info` |
| 194 | 0.20 | minase lib | `protocol::usi::tests::partial_info_uses_lowerbound_and_resignation_uses_completed_score` |
| 194 | 0.31 | minase lib | `protocol::usi::tests::resignation_repetition_band_is_excluded_at_every_threshold` |
| 194 | 0.02 | minase lib | `protocol::usi::tests::multipv::multipv_lines_are_ranked_and_share_statistics_even_without_a_score` |
| 194 | 0.05 | minase lib | `protocol::usi::tests::byoyomi_margin_accepts_bounds_and_rejects_invalid_values_without_changing_it` |
| 194 | 0.38 | minase lib | `protocol::usi::tests::draw_value_r1_parsing_accepts_signed_bounds_and_preserves_rejected_values` |
| 194 | 0.06 | minase lib | `protocol::usi::tests::position_tracks_absolute_ply_from_sfen_and_moves` |
| 194 | 0.02 | minase lib | `protocol::usi::tests::go_time_arguments_are_accepted_and_normalized_per_side` |
| 194 | 0.15 | minase lib | `protocol::usi::tests::usi_variant_accepts_only_chushogi` |
| 194 | 0.12 | minase lib | `protocol::usi::tests::go_clock_requires_opponent_time_only_when_time_advantage_applies` |
| 194 | 0.12 | minase lib | `protocol::usi::tests::draw_value_r1_selects_the_root_side_option` |
| 194 | 0.05 | minase lib | `protocol::usi::tests::article_31_resignation_repetition_band_returns_a_legal_move_or_resigns` |
| 193 | 0.03 | minase lib | `protocol::usi::tests::go_invalid_arguments_and_lifecycle_are_rejected_without_bestmove` |
| 193 | 0.20 | minase lib | `protocol::cecp::tests::time_and_otim_are_stored_in_either_order_and_normalized` |
| 193 | 0.25 | minase lib | `protocol::usi::tests::article_33_ruleset_values_are_validated_and_pending_survives_rejection` |
| 193 | 0.51 | minase lib | `protocol::cecp::tests::result_lines_take_the_white_viewpoint_and_appear_once` |
| 193 | 0.33 | minase lib | `protocol::cecp::tests::usermove_legs_must_be_continuous` |
| 193 | 0.03 | minase lib | `search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` |
| 193 | 0.06 | minase lib | `search::alphabeta::tests::handle::dropping_search_handle_requests_stop_and_joins_the_thread` |
| 193 | 0.15 | minase lib | `protocol::cecp::tests::new_without_ruleset_fails_with_typed_source` |
| 193 | 0.02 | minase lib | `protocol::usi::tests::nn_diagnostics::nn_eval_requires_mcts_and_preparation_without_creating_files` |
| 192 | 0.07 | minase lib | `protocol::cecp::tests::time_commands_are_accepted_and_normalized_to_milliseconds` |
| 192 | 0.07 | minase lib | `protocol::cecp::tests::protover_declares_the_feature_set_with_done_last` |
| 192 | 0.03 | minase lib | `search::searcher::tests::search_options_reject_wrong_value_kinds_without_panicking` |
| 191 | 0.04 | minase lib | `search::searcher::tests::alpha_beta_options_reject_unknown_names_and_out_of_range_values` |
| 191 | 0.12 | minase lib | `search::alphabeta::tests::history::history_tables_clear_removes_previous_search_values_and_ponder_mark` |
| 171 | 0.33 | trainer lib | `nnue::simple::tests::exported_network_matches_integer_equations_and_folds_unseen_buckets` |
| 155 | 0.20 | minase lib | `eval::nnue::network::tests::format::header_rejections_distinguish_all_causes` |
| 152 | 0.16 | minase lib | `eval::nnue::network::tests::format::roundtrips_and_dispatch_for_both_structures` |

## 経過時間が1秒以上のテスト（全テストバイナリ、--test-threads=4 で --report-time）

| 秒 | テスト |
|---|---|
| 13.058 | `nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` |
| 11.962 | `cpu_resume_around_and_inside_epoch_is_bit_identical_with_changed_budgets` |
| 11.732 | `nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget` |
| 7.218 | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_matches_eager_update_once_per_move_across_rules` |
| 5.687 | `nnue::simple::gpu::training_tests::cpu_marked_and_legacy_resume_match_uninterrupted_training` |
| 4.651 | `cli_time_limit_preserves_checkpoint_and_resume_matches_continuous_training` |
| 4.493 | `games_filter_in_specified_order_and_preserve_details_and_records` |
| 3.910 | `protocol::usi::tests::diagnostics::invalid_diagnostic_arguments_leave_the_session_running` |
| 3.331 | `minase_cecp_match_is_failure_free_and_matches_usi` |
| 3.313 | `selfplay_gen::output::tests::rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics` |
| 3.175 | `cpu_training_discards_the_tail_and_records_epochs` |
| 3.119 | `protocol::usi::tests::article_31_incremental_and_replaced_positions_match_full_replay` |
| 3.094 | `cpu_validation_interval_does_not_change_training` |
| 3.030 | `subsampling_changes_only_training_and_spill_resume_repeats_it` |
| 2.875 | `nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` |
| 2.763 | `continuous_and_resumed_training_match_weights_moments_losses_and_exports` |
| 2.743 | `nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members` |
| 2.682 | `diagnostics::bench::tests::accumulator_counts_include_all_workers_and_exclude_previous_runs` |
| 2.625 | `harness::engine::tests::ponder_stops_before_resources_on_cutoff_and_opponent_failures` |
| 2.562 | `validation_plateau_keeps_first_trained_checkpoint_across_resume` |
| 2.500 | `cpu_spill_training_resumed_mid_epoch_matches_the_uninterrupted_run` |
| 2.482 | `simple_removal_includes_prince_and_records_last_royal_removal` |
| 2.415 | `protocol::usi::tests::diagnostics::bench_repetitions_report_runs_and_median` |
| 2.298 | `cpu_records_initial_validation_planned_updates_and_tatara_export` |
| 2.242 | `search::alphabeta::tests::partial::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches` |
| 2.216 | `search::alphabeta::tests::network::both_structures_search_all_bench_positions_to_depth_three` |
| 2.193 | `validation_exports_best_weights_even_when_training_moves_farther` |
| 2.101 | `protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads` |
| 1.956 | `protocol::usi::tests::diagnostics::bench_and_perft_preserve_game_settings_and_search_state` |
| 1.821 | `protocol::usi::tests::diagnostics::bench_needs_no_setup_and_is_reproducible` |
| 1.674 | `game::adjudication::tests::reference::articles_21_23_31_32_random_games_match_full_generation` |
| 1.653 | `simple_moves_record_capture_of_last_king_without_static_evaluation` |
| 1.479 | `predecessor::tests::input::lion_record_accepts_empty_square_with_falcon_and_promoted_lion` |
| 1.472 | `diagnostics::bench::tests::total_node_counts_are_reproducible_across_runs` |
| 1.454 | `random_usi_match_output_is_independent_of_concurrency` |
| 1.437 | `rules_are_parsed_and_checked_for_every_teacher` |
| 1.416 | `continuous_and_resumed_training_match_all_weights_states_losses_and_outputs` |
| 1.398 | `resume_rejects_trajectory_changes_before_writing` |
| 1.347 | `checkpoint_rejects_corruption_and_output_directory_must_be_empty` |
| 1.314 | `resume_fills_the_lowest_gap_and_preserves_later_records` |
| 1.266 | `protocol::usi::tests::diagnostics::diagnostics_flush_every_line` |
| 1.219 | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_and_23_forbidden_tt_killer_and_quiet_moves_do_not_consume_ranks_or_nodes` |
| 1.177 | `resume_rejects_trajectory_changes_and_input_changes_before_writing` |
| 1.127 | `search::mcts::driver::tests::seeded_games_match_the_referee_without_terminal_inference` |
| 1.045 | `search::alphabeta::tests::draw_value::article_31_r1_draw_value_keeps_repetition_win_and_loss_in_their_band` |
| 1.039 | `harness::engine::tests::cecp_preflight_rejects_eof_and_missing_initialization_pong` |
| 1.035 | `protocol::cecp::tests::commands_requiring_ruleset_reject_and_allow_later_setup` |
| 1.010 | `search::alphabeta::tests::repetition_band::r1_repetition_band_scores_do_not_update_correction_history` |
| 1.009 | `nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions` |

## `tools/train/zero/tests/`の経過時間が1秒以上のテスト

GPUを隠し（`CUDA_VISIBLE_DEVICES=`）、`unittest discover --durations 40`で測った。330件を実行し、2件が飛ばされ、1件が失敗した。
失敗したのは`test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers`であり、2ランクのDDPを子プロセスで起動する処理が180秒の期限を超えた。同じ日の負荷の低い実行では通っていたので、負荷に依存する不安定なテストとして扱う。

| 秒 | テスト |
|---|---|
| 180.1 | `tests.test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers` |
| 23.9 | `tests.test_train.TrainTests.test_one_and_two_ranks_have_the_same_updates` |
| 17.1 | `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` |
| 15.6 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_resume_rejects_changed_sampling_conditions` |
| 15.4 | `tests.test_train.TrainTests.test_resume_can_change_world_size_and_replay_threads` |
| 15.3 | `tests.test_cli.SamplesArgumentTests.test_samples_accepts_latest_or_positive_integer` |
| 13.8 | `tests.test_train.TrainTests.test_resume_checks_raw_paths_sizes_and_training_validation_counts` |
| 12.8 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_integer_samples_resume_preserves_selection_and_finishes` |
| 12.3 | `tests.test_train.TrainTests.test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected` |
| 11.4 | `tests.test_train.TrainTests.test_invalid_arguments_and_missing_files_return_one_error_line` |
| 9.2 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_checkpoint_without_samples_can_initialize_but_cannot_resume` |
| 8.6 | `tests.test_compile.CompileTests.test_gradient_tool_writes_cpu_results_from_init_and_an_external_directory` |
| 7.2 | `tests.test_fabric.FabricTests.test_only_rank_zero_computes_provenance` |
| 6.5 | `tests.test_lr_schedule.DistributedLearningRateTests.test_learning_rate_contract_in_torchrun` |
| 6.5 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_cli_requires_latest_data_and_rejects_non_suffix_order` |
| 6.4 | `tests.test_fabric.FabricTests.test_invalid_batch_conditions_fail_before_loading` |
| 5.6 | `tests.test_train.TrainTests.test_init_carries_momentum_and_optimizer_steps_with_new_settings` |
| 5.1 | `tests.test_train.TrainTests.test_final_checkpoint_recreates_outputs_without_updates` |
| 5.1 | `tests.test_train.TrainTests.test_resume_uses_recorded_provenance_without_rechecking_content_hash` |
| 4.1 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_larger_replay_buffer_trains_one_latest_cycle_worth_without_duplicates` |
| 3.8 | `tests.test_fixture.FixtureTests.test_other_weights_are_rejected_before_output` |
| 3.3 | `tests.test_fabric.FabricTests.test_process_group_cleanup_on_success_and_exception_in_torchrun` |
| 3.2 | `tests.test_compare_validation.ComparisonFileTests.test_cpu_cli_with_two_initialized_networks_writes_means_matching_diagnostics` |
| 3.0 | `tests.test_accumulation.AccumulationTests.test_each_forward_disables_backward_autocast_and_restores_the_callers_setting` |
| 3.0 | `tests.test_train.TrainTests.test_empty_training_diagnostic_sample_is_rejected_before_updates` |
| 3.0 | `tests.test_train.DataListTests.test_invalid_data_lists_report_filename_and_one_error_line` |
| 2.4 | `tests.test_fixture.FixtureTests.test_fixture_eval_preserves_all_positions_and_legal_labels` |
| 1.9 | `tests.test_fixture.FixtureTests.test_init_is_complete_and_records_only_initialization_summary` |
| 1.9 | `tests.test_fabric.FabricTests.test_train_outside_torchrun_and_missing_environment_variables_fail` |
| 1.8 | `tests.test_export.ExportTests.test_export_matches_init_bytes_and_reports_written_checksum` |
| 1.8 | `tests.test_external.ExternalEvaluationTests.test_cli_records_provenance_and_does_not_modify_checkpoint` |
| 1.8 | `tests.test_export.ExportTests.test_existing_output_raises_and_cli_preserves_its_contents` |
| 1.4 | `tests.test_runner.CycleTests.test_branch_cycles_keep_outputs_records_seeds_and_networks_separate` |
| 1.2 | `tests.test_rl.SeedLedgerTests.test_empty_ledger_records_interval_and_utc_seconds` |
| 1.2 | `tests.test_rl.ResignCalibrationTests.test_calibration_rejects_invalid_fields_types_ranges_and_order` |
| 1.2 | `tests.test_rl.SeedLedgerTests.test_missing_ledger_is_not_created` |
| 1.2 | `tests.test_rl.ResignCalibrationTests.test_cli_applies_summaries_and_games_in_given_order_without_writing_state` |
