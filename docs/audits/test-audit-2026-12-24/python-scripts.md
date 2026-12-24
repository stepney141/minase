# `scripts/`と`tools/lishogi-bot/`のPythonのテストの候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、`scripts/`と`tools/lishogi-bot/`のPythonのテストの範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の3つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| PS1 | 無人改善ループの実行器scripts/loop/のPythonのテスト（2026年12月2日の監査より後に追加された） | 68→124 |
| PS2 | vast.aiの計算機を操作するスクリプト群scripts/vast/のPythonのテスト | 259→275 |
| PS3 | scripts/のci、bench、lishogi、releaseのPythonのテスト、lishogiのBot用ブリッジtools/lishogi-bot/のテスト、および学習系列の進捗図tools/train/progress/のテスト | 222→242 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では2回に分けて適用したので、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の「適用」は候補の全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたこと、「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が必要なために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A PS1-01 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_strength_toml_loads_single_gate_contract`、`scripts/loop/test_loop_phase3.py`の`test_load_all_workstation_kinds_in_order_strength_speed_cleanup` | 適用 |
| A PS1-02 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_load_kind_file_rejects_unknown_strategy_and_missing_required_fields` | 適用 |
| A PS1-03 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_load_kinds_dir_rejects_duplicate_order_and_sorts_by_order`、`test_load_kinds_dir_sorts_by_order_instead_of_name`、`test_load_kinds_dir_rejects_duplicate_order`ほか1件 | 適用 |
| A PS1-04 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_check_allowed_paths_accepts_whitelisted_and_rejects_excluded_or_outside` | 適用 |
| A PS1-05 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_concurrency_external_measurement_detection_and_markdown_rendering`、`test_concurrency_reserves_three_cores_and_rejects_no_capacity`、`test_external_measurement_ignores_own_pid_or_run_directory`ほか1件 | 適用 |
| A PS1-06 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_shared_ledger_seed_intervals_resubmission_rules_and_ltc_h0_streak`、`test_shared_ledger_allocates_disjoint_seed_intervals_after_reload`、`test_shared_ledger_allows_unmeasured_resubmissions_but_limits_measured_lineages`ほか1件 | 適用 |
| A PS1-07 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_start_rejects_missing_notify_on_vast_budget_and_dirty_cargo_dir`、`test_start_with_positive_vast_budget_requires_notify_command`、`test_start_rejects_uncommitted_cargo_changes` | 適用 |
| A PS1-08 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_out_of_path_commit_and_mismatched_harness_checksum_stop_before_match` | 適用 |
| A PS1-09 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_stop_marker_resumes_same_dir_and_seed_then_adopts_and_supports_extend_finish` | 適用 |
| A PS1-10 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_startup_reconciliation_prevents_double_submission_and_double_branch_advance` | 適用 |
| A PS1-11 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_session_two_consecutive_failures_and_kind_limit_allows_undecided_to_finish`、`test_two_consecutive_session_failures_disable_kind_after_success_resets_streak`、`test_kind_limit_blocks_new_sessions_but_allows_undecided_proposal_to_finish`ほか3件 | 適用 |
| A PS1-12 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_runner_signals_process_group_on_stop_budget_and_midrun_fault_and_verifies_records`、`test_runner_stops_active_match_for_stop_marker_and_resumes_with_premerge_checks`、`test_run_cli_sigterm_ends_match_process_group`ほか2件 | 適用 |
| A PS1-13 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_output_schema_json_is_valid_strict_object_schema` | 適用 |
| A PS1-14 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_build_session_prompt_includes_only_five_required_components` | 適用 |
| A PS1-15 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_start_requires_perspectives_md_and_session_reads_copied_perspectives`、`test_start_rejects_missing_perspectives`、`test_session_reads_copied_perspectives_after_source_changes`ほか2件 | 適用 |
| A PS1-16 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_invalid_schema_session_two_consecutive_failures_needs_user_and_ledger_tamper`、`test_invalid_output_and_missing_commit_disable_kind_without_measurement`、`test_needs_user_session_transitions_run_to_needs_investigation`ほか7件 | 適用 |
| A PS1-17 | 補強または書き直し | `scripts/loop/test_loop_phase3.py`の`test_speed_and_cleanup_selection_boundaries`、`test_speed_bench_keeps_only_matching_candidates_above_parent_width`、`test_speed_staged_gate_requires_gain_and_both_time_budgets`ほか1件 | 適用 |
| A PS1-18 | 補強または書き直し | `scripts/loop/test_loop_phase3.py`の`test_speed_stacks_kept_commits_runs_staged_gate_above_35pct_and_advances_loop_branch`、`test_speed_below_35pct_skips_staged_gate_keeps_speed_branch_and_omp_uses_stacked_parent`、`test_cleanup_rejects_mismatch_caps_at_five_kept_commits_and_never_advances_loop_branch` | 適用 |
| A PS1-19 | 補強または書き直し | `scripts/loop/test_loop_phase3.py`の`test_two_consecutive_invalid_parent_widths_after_retry_trigger_needs_investigation` | 適用 |
| A PS1-20 | 補強または書き直し | `scripts/loop/test_loop_phase3.py`の`test_duplicate_bench_patch_rejected_single_commit_speed_gate_allowed_and_budget_end_runs_final_unchanged_check`、`test_duplicate_bench_patch_rejected_and_single_commit_speed_gate_adopts`、`test_exhausted_budget_leaves_kept_cleanup_unverified_until_extend`ほか2件 | 適用 |
| A PS1-21 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_loads_all_four_kinds_in_order_and_validates_training_branch`、`test_loads_all_four_kinds_in_order_with_training_contract`、`test_training_kind_rejects_missing_required_fields`ほか1件 | 適用 |
| A PS1-22 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_paired_bootstrap_zero_upper_bound_discarded_bounds_and_top_two_selection`、`test_discarded_5_percent_and_score_rate_10_and_90_percent_boundaries` | 一部適用 |
| A PS1-23 | 判断保留 | `scripts/loop/test_loop_phase5.py`の`test_paired_bootstrap_matches_independent_reference_quantiles` | SPEC_UNCLEAR |
| A PS1-24 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_parses_up_to_three_training_branches_and_rejects_invalid_settings` | 適用 |
| A PS1-25 | 補強または書き直し | `scripts/loop/test_loop_phase5.py` `LoopTrainingIntegrationTests.test_minimum_vast_budget_requires_two_controls_plus_one_branch` → `TrainingBudgetTests.test_minimum_vast_budget_requires_two_controls_plus_one_branch`。 | 適用 |
| A PS1-26 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_training_coordinator_runs_controls_first_skips_incomplete_and_extends_top_two_without_double_settlement` | 適用 |
| A PS1-27 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_generation_seed_offset_avoids_nas_seed_ledger_intervals_and_stays_under_billion` | 適用 |
| A PS1-28 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_recovery_handles_pre_reserve_crash_stopped_salvaged_instance_and_manual_user_deletion`、`test_recovery_before_reservation_keeps_branch_queued`、`test_recovery_of_stopped_rental_copies_only_branch_and_preserves_it_on_copy_failure`ほか2件 | 適用 |
| A PS1-29 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_training_session_rejects_worktree_commit_and_eval_checks_pinned_harness_sha256`、`test_pinned_harness_tampering_blocks_training_at_startup`、`test_training_sessions_that_commit_are_rejected_before_branch_registration`ほか1件 | 適用 |
| A PS1-30 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_vast_disabled_still_evaluates_trained_branches_and_needs_user_stops_before_ranking`、`test_vast_disabled_still_evaluates_trained_branches`、`test_training_session_needs_user_stops_before_ranking`ほか1件 | 適用 |
| A PS1-31 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_start_and_run_training_materialize_missing_source_archive` | 適用 |
| A PS1-32 | 補強または書き直し | `scripts/loop/test_loop_phase6.py` `BranchCommitVerificationAndAdoptionCountTests.test_estimate_end_of_run_hours_boundaries` → `EndOfRunEstimateTests.test_estimate_end_of_run_hours_boundaries`。 | 適用 |
| A PS1-33 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_hachu_command_real_manifest_validation_resumed_interrupted_flag_and_all_discarded`、`test_hachu_command_uses_handicap_conditions_for_fixed_pairs`、`test_hachu_inspection_requires_complete_pairs_and_reports_discarded_pairs`ほか1件 | 適用 |
| A PS1-34 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_renderer_preserves_identifiers_excludes_ranked_training_from_table1_and_handles_missing_session_cost` | 一部適用 |
| A PS1-35 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_natural_completion_with_two_adoptions_runs_overall_ltc_and_hachu_even_when_workstation_budget_exhausted_without_reverting_or_counting_ltc_h0`、`test_single_stacked_speed_adoption_counts_as_one_adoption_and_runs_only_hachu_not_overall_ltc`、`test_zero_adoptions_skips_both_overall_ltc_and_hachu_and_writes_retrospective` | 適用 |
| A PS1-36 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_deadline_boundaries_at_26h_and_2h_and_mid_audit_deadline_expiry_interrupts_resumably`、`test_audit_deadline_accepts_exact_and_surplus_time_but_skips_shortfall`、`test_session_does_not_start_inside_audit_time_reserve`ほか2件 | 適用 |
| A PS1-37 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_stop_resumes_with_real_interrupted_flag_handles_partial_init_and_handles_extend_with_new_head`、`test_audit_stop_resumes_after_partial_initialization`、`test_extending_with_new_head_archives_superseded_audit`ほか1件 | 適用 |
| A PS1-38 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_finish_skips_conditional_audits_and_records_skipped_items_in_retrospective` | 適用 |
| A PS1-39 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_unconfirmed_vast_deletion_blocks_completion`、`test_finish_preserves_reservation_when_deleting_a_salvaged_rental_fails` | 適用 |
| B PS1-01／A PS1-01 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_strength_toml_loads_single_gate_contract`、`scripts/loop/test_loop_phase3.py`の`test_load_all_workstation_kinds_in_order_strength_speed_cleanup` | 一部適用 |
| B PS1-02／A PS1-02 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_load_kind_file_rejects_unknown_strategy_and_missing_required_fields` | 適用 |
| B PS1-03／A PS1-07 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_start_with_positive_vast_budget_requires_notify_command`、`test_start_rejects_uncommitted_cargo_changes` | 適用 |
| B PS1-04／A PS1-10 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_startup_reconciliation_checks_match_intent_and_reuses_seed_and_directory`、`test_startup_reconciliation_holds_unresolved_rental_reservation` | 適用 |
| B PS1-05／A PS1-11 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_two_consecutive_session_failures_disable_kind_after_success_resets_streak`、`test_kind_limit_blocks_new_sessions_but_allows_undecided_proposal_to_finish` | 適用 |
| B PS1-06／A PS1-12 | 補強または書き直し | `scripts/loop/test_loop_phase1.py`の`test_workstation_budget_expiring_during_match_interrupts_and_signals_child`、`test_run_cli_sigterm_ends_match_process_group` | 適用 |
| B PS1-07／A PS1-14 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_build_session_prompt_includes_only_five_required_components` | 適用 |
| B PS1-08／A PS1-16 | 補強または書き直し | `scripts/loop/test_loop_phase2.py`の`test_invalid_output_and_missing_commit_disable_kind_without_measurement`、`test_omp_hard_timeout_stops_scope`、`test_omp_sigterm_stops_scope` | 適用 |
| B PS1-09／A PS1-20 | 補強または書き直し | `scripts/loop/test_loop_phase3.py`の`test_exhausted_budget_leaves_kept_cleanup_unverified_until_extend`、`test_successful_bench_charges_elapsed_time_before_stack_review` | 適用 |
| B PS1-10／A PS1-11、18、19、20 | 補強または書き直し | phase1の保留後の進行と種別上限、およびphase3の速度の採用、整理の保持上限、測定幅の再試行、重複測定、予算枯渇・延長の事例。 | 一部適用 |
| B PS1-11／A PS1-23 | 補強または書き直し、判断保留 | `scripts/loop/test_loop_phase5.py`の`test_paired_bootstrap_matches_independent_reference_quantiles` | SPEC_UNCLEAR |
| B PS1-12／A PS1-28、31 | 補強または書き直し | `scripts/loop/test_loop_phase5.py`の`test_recovery_of_stopped_rental_copies_only_branch_and_preserves_it_on_copy_failure`、`test_start_and_run_training_materialize_missing_source_archive` | 適用 |
| B PS1-13／A PS1-32 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_audit_deadline_accepts_exact_and_surplus_time_but_skips_shortfall` | 適用 |
| B PS1-14／A PS1-36 | 補強または書き直し | `scripts/loop/test_loop_phase6.py`の`test_completed_hachu_start_leaves_only_head_time_to_reserve` | 適用 |
| A PS2-01 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_run_branch_create_failure_preupload_projection_and_fault_tolerant_cleanup` | 一部適用 |
| A PS2-02 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_reconcile_labeled_instances_salvages_destroys_and_notifies_on_destroy_failure` | 適用 |
| A PS2-03 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_auth_failure_returns_false_and_prevents_rental`、`test_auth_failure_returns_false_and_empty_instance_list`、`test_auth_failure_prevents_rental_and_notifies` | 適用 |
| A PS2-04 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_cycle_worker_suppresses_intermediate_checkpoint_polls_and_returns_75_on_cap_exceeded` | 適用 |
| A PS2-05 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_transfer_estimate_applies_replay_cap_and_one_retry_multiplier` | 適用 |
| A PS2-06 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_reservation_formula_and_exact_budget_boundary`、`test_reservation_includes_both_transfer_directions_and_stopped_disk`、`test_offer_is_accepted_at_budget_but_not_below_it` | 適用 |
| A PS2-07 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_first_cycle_cost_projection_and_transfer_cap_guard`、`test_offer_query_malformed_offer_handling_label_isolation_and_stopped_billing` | 適用 |
| A PS2-08 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_check_outputs_runs_when_deployed_to_shallow_directory`、`test_check_outputs_selects_distinct_usi_batches_and_backend_comparisons` | 適用 |
| A PS2-09 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_prepare_and_verify_hardlinks_teachers_replaces_parent_net_and_forbids_symlinks`、`test_prepare_and_verify_reject_missing_chunk_listed_in_summary_and_mismatched_last_cycle` | 適用 |
| A PS2-10 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_ensure_source_archive_materializes_tar_from_git_and_rejects_bad_inputs` | 適用 |
| A PS2-11 | 補強または書き直し | `scripts/vast/common/test_common.py`の`test_inspection_validates_every_header_and_summary_field` | 適用 |
| A PS2-12 | 補強または書き直し | `scripts/vast/spsa/test_spsa.py`の`test_onstart_deadline_length_and_shell_syntax`、`scripts/vast/nnue/test_generation_chain.py`の`test_rents_for_training_only_and_records_each_generation`、`scripts/vast/nnue/test_teacher_generation.py`の`test_bid_and_fixed_machine_settings_are_sent` | 適用 |
| A PS2-13 | 補強または書き直し | `scripts/vast/common/test_common.py`の`test_sparse_search_requires_a_pair_with_values_in_range`、`scripts/vast/nnue/test_generation_chain.py`の`test_sparse_options_require_a_valid_pair_before_renting`、`scripts/vast/nnue/test_teacher_generation.py`の`test_sparse_generation_arguments_are_validated_before_renting` | 適用 |
| A PS2-14 | 補強または書き直し | `scripts/vast/nnue/test_teacher_generation.py`の`test_rsync_24_accepts_published_books_on_next_collection` | 適用 |
| A PS2-15 | 補強または書き直し | `scripts/vast/nnue/test_teacher_generation.py`の`test_normal_exit_collects_again_deletes_and_chain_reads_accepted_books` | 適用 |
| A PS2-16 | 補強または書き直し | `scripts/vast/common/test_common.py`の`test_rsync_push_ignores_existing_files_and_uses_saved_ssh_address`、`test_teacher_upload_budget_covers_measured_throughput_and_reserves_cleanup`、`test_transfer_limit_uses_decimal_megabytes_and_reserves_ten_minutes` | 適用 |
| A PS2-17 | 補強または書き直し | `scripts/vast/nnue/test_generation_chain.py`の`test_steps_run_in_order_with_environment_and_publish_done_last` | 適用 |
| A PS2-18 | 補強または書き直し | `scripts/vast/spsa/test_spsa.py`の`test_launch_rejects_invalid_arguments_before_vastai` | 適用 |
| A PS2-05／B PS2-01 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_transfer_estimate_applies_replay_cap_and_one_retry_multiplier` | 適用 |
| A PS2-03／B PS2-02 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_auth_failure_prevents_rental_and_notifies` | 適用 |
| A PS2-02／B PS2-03 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_reconcile_labeled_instances_salvages_destroys_and_notifies_on_destroy_failure` | 適用 |
| A PS2-08／B PS2-04 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_check_outputs_selects_distinct_usi_batches_and_backend_comparisons`、`test_check_outputs_fails_when_one_comparison_rejects_the_candidate` | 適用 |
| A PS2-07／B PS2-05 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_offer_query_pairs_storage_and_price_sort_with_their_values`、`test_offer_missing_transfer_price_is_not_selected`、`test_actual_cost_charges_running_and_stopped_intervals_at_their_rates`ほか1件 | 適用 |
| A PS2-01／B PS2-06 | 補強または書き直し | `scripts/vast/zero/test_vast_zero.py`の`test_corrupt_transfer_journal_uses_reserved_cost_even_if_notification_fails`、`test_first_cycle_projection_over_reservation_recovers_then_holds` | 一部適用 |
| A PS2-16／B PS2-07 | 補強または書き直し | `scripts/vast/common/test_common.py`の`test_rsync_push_ignores_existing_files_and_uses_saved_ssh_address`、`test_teacher_upload_budget_covers_measured_throughput_and_reserves_cleanup` | 適用 |
| A PS3-01 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_driver_faults.py`の`test_runner_fires_watchdog_even_while_http_post_blocks_and_handles_info_string_error` | 適用 |
| A PS3-02 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_driver_faults.py`の`test_usi_process_tags_search_id_detects_eof_and_force_kills_unresponsive_child` | 適用 |
| A PS3-03 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_session.py`の`test_handshake_options_usinewgame_first_move_ponder_hit_and_erosion_fallback` | 適用 |
| A PS3-04 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_session.py`の`test_uncertain_post_reconciliation_four_branches_and_max_one_retry` | 適用 |
| A PS3-05 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_session.py`の`test_resignation_errors_watchdogs_opening_abort_and_correspondence_checkin_and_timer_cancellation` | 適用 |
| A PS3-06 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_session.py`の`test_ponder_miss_skip_ponder_when_opponent_already_replied_and_unsolicited_bestmove_fault` | 適用 |
| A PS3-07 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_session.py`の`test_disconnect_immediately_revokes_search_and_reconnect_never_uses_ponderhit_or_stale_connection` | 適用 |
| A PS3-08 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_replay_fixtures.py`の`test_50YypZq3_regression_never_crushes_low_main_time_to_1ms_byoyomi`、`test_cvhZnb5v_mid_byoyomi_reconnect_uses_snapshot_remaining_byoyomi` | 適用 |
| A PS3-09 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_replay_fixtures.py`の`test_atUyB0E8_fischer_and_byoyomi_full_game_with_ponder_hits_and_misses` | 適用 |
| A PS3-10 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_replay_fixtures.py`の`test_correspondence_fixtures_0Ohthg7U_and_Y1Eow088_checkin_cycles` | 適用 |
| A PS3-11 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_http_client.py`の`test_ndjson_chunk_splitting_heartbeats_post_endpoints_and_token_redaction` | 適用 |
| A PS3-12 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_load_config_reads_path_object_and_wraps_os_error_without_filesystem_io`、`test_load_config_reads_utf8_toml_and_reports_unreadable_files` | 適用 |
| A PS3-13 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_enforces_usi_and_numeric_boundaries` | 適用 |
| A PS3-14 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_parses_correspondence_game_full_and_game_state_and_chat`、`test_parses_account_and_event_stream_messages` | 適用 |
| A PS3-15 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_four_field_sfen_turn_for_black_and_white_starts`、`test_parse_moves`、`test_parse_moves_accepts_usi_moves_and_rejects_malformed_tokens`ほか1件 | 適用 |
| A PS3-16 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_coordinator.py`の`test_startup_burst_prioritizes_my_turn_games_and_deduplicates` | 適用 |
| A PS3-17 | 補強または書き直し | `tools/lishogi-bot/tests/integration/test_usi_integration.py`の`test_real_minase_handshake_normal_search_ponderhit_ponder_stop_and_quit` | 適用 |
| A PS3-18 | 補強または書き直し | `tools/lishogi-bot/tests/integration/test_usi_integration.py`の`test_cli_self_check_succeeds_without_bot_token` | 適用 |
| A PS3-19 | 補強または書き直し | `scripts/bench/test_bench_compare.py`の`test_cpu_pinning_wraps_only_search_launch_with_taskset_and_rejects_negative_cpu` | 適用 |
| A PS3-20 | 補強または書き直し | `scripts/bench/test_check_bench_unchanged.py`の`test_pull_request_uses_other_parent_of_checkout` | 適用 |
| A PS3-21 | 補強または書き直し | `scripts/bench/test_check_bench_unchanged.py`の`test_both_sides_with_same_engine_error_fail_validation` | 適用 |
| A PS3-22 | 補強または書き直し | `scripts/bench/test_check_bench_unchanged.py`の`test_score_only_difference_fails`、`test_position_order_is_compared` | 適用 |
| A PS3-23 | 補強または書き直し | `scripts/bench/test_check_bench_unchanged.py`の`test_both_sides_changing_and_independent_merges`、`test_invalid_declarations_outside_range_are_reported_and_ignored`、`test_legacy_revert_without_target_and_revert_of_it`ほか1件 | 適用 |
| A PS3-24 | 補強または書き直し | `scripts/ci/test_check_workflow_tests.py`の`test_ci_workflow_requires_lishogi_bot_unit_and_integration_suites` | 適用 |
| A PS3-25 | 補強または書き直し | `scripts/ci/test_check_clock_exceptions.py`の`test_a_call_outside_an_approved_let_is_rejected`、`scripts/ci/test_check_workflow_tests.py`の`test_step_name_does_not_count_as_test_execution`、`test_feature_runner_in_name_or_echo_does_not_count`、`test_single_package_nextest_does_not_replace_workspace_tests`ほか1件 | 適用 |
| A PS3-26 | 補強または書き直し | `scripts/ci/test_check_research_archive.py`の`test_pure_active_doc_with_project_specific_heading_is_rejected`、`test_coupled_doc_without_active_plan_or_proposal_referrer_must_be_split_or_archived`、`test_coupled_appendix_disclaimer_also_requires_active_referrer_on_owner` | 適用 |
| A PS3-27 | 補強または書き直し | `scripts/ci/test_check_research_archive.py`の`test_unindexed_active_or_archived_doc_is_reported`、`test_doc_listed_in_wrong_section_or_duplicated_is_reported`、`test_missing_or_legacy_section_heading_in_research_readme_is_reported` | 適用 |
| A PS3-28 | 補強または書き直し | `scripts/lishogi/test_select_validation_games.py`の`test_invalid_json_and_missing_arguments_report_one_line`、`test_rejects_malformed_ndjson_without_creating_outputs` | 適用 |
| A PS3-29 | 統合 | `scripts/lishogi/test_select_validation_games.py`の`test_exclusion_uses_inclusive_minimum_rating_and_plies`、`test_all_ten_filters_report_their_reason` | 適用 |
| A PS3-30 | 補強または書き直し | `tools/train/progress/test_series_progress.py`の`test_six_panels_use_defined_metrics_and_secondary_cycle_axis` | 適用 |
| A PS3-19／B PS3-01 | 補強または書き直し | `scripts/bench/test_bench_compare.py`の`test_cpu_option_pins_searches_but_not_builds`、`test_negative_cpu_is_rejected_as_invalid_argument`、`test_run_usi_launches_child_with_requested_affinity`ほか1件 | 適用 |
| A PS3-24／B PS3-02 | 補強または書き直し | `scripts/ci/test_check_workflow_tests.py`の`test_ci_workflow_requires_lishogi_bot_unit_and_integration_suites` | 適用済み |
| A PS3-18／B PS3-03 | 補強または書き直し | `tools/lishogi-bot/tests/integration/test_usi_integration.py`の`test_cli_self_check_succeeds_without_bot_token`、`tools/lishogi-bot/tests/unit/test_driver_faults.py`の`test_self_check_rejects_mismatched_network_digest_before_search`、`test_self_check_rejects_invalid_expected_digest_before_engine_launch` | 適用 |
| A PS3-12／B PS3-04 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_load_config_reads_utf8_toml_and_reports_unreadable_files` | 適用済み |
| A PS3-15／B PS3-05 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_parse_moves_accepts_usi_moves_and_rejects_malformed_tokens` | 適用 |
| A PS3-14／B PS3-06 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_config.py`の`test_parses_correspondence_game_full_and_game_state_and_chat`、`test_parses_account_and_event_stream_messages`、`test_game_state_rejects_invalid_clock_values_and_winner`ほか1件 | 適用 |
| A PS3-01／B PS3-07 | 補強または書き直し | `tools/lishogi-bot/tests/unit/test_driver_faults.py`の`test_runner_fires_watchdog_while_http_post_is_blocked`、`test_runner_reports_engine_error_instead_of_handshake_timeout` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| PS-G01 | PS1 | 通常の段階ゲートでの測定条件の同一性。STCとLTCの時間条件、規則、検定仮説、評価ファイルを個別に変えたマニフェストを拒否し、異なる条件の記録からは採用しない。 | 設計書309〜310行、365〜367行、`docs/guides/sprt.md:57-63,95-112` | 層1、層2 | A |
| PS-G02 | PS1 | 借用機を削除した後の一覧の再確認。削除要求が正常終了しても一覧に同じ札が残る場合と再照会できない場合に、未確認のまま精算、終了しない。 | 設計書589行、599〜600行 | 層2 | A |
| PS-G03 | PS1 | 学習の固定相手との評価における測定の真正性。版、統計モード、探索制限の種類、ネットの検査和、ペア番号の欠落と重複、開始局面の不一致を検査し、初回評価と再開を各1例確かめる。 | 設計書502〜504行、524〜529行、`crates/minase/src/bin/minase/match_runner/storage.rs:8-24,37-38` | 層1、層2 | A |
| PS-G04 | PS1 | LTCの上限延長と同一測定の再開。実行器が同一ディレクトリに`--resume --target-pairs`を送り、確定済みの対局と既存のシードを保つ。 | 設計書378〜384行、`docs/guides/sprt.md:112` | 層2 | A |
| PS-G05 | PS1 | 測定中断後の時間の二重計上防止。同じ累積時間の再記録、累積時間の増加、およびSTCからLTCへの切替の各場合と、再読込後の残時間とが正しいことを実ファイルの台帳で確かめる。 | 設計書246〜250行、688行、`crates/minase/src/bin/minase/match_runner/storage.rs:32-34` | 層1 | A |
| PS-G06 | PS1 | 実測定の開始直前に保護対象が変更された場合の扱い。`start`後の`.cargo/`や評価ファイルの変更、および実行時のスレッド数と置換表容量の不一致について、対局を開始しないこと（または中止すること）と、候補と基準での扱いの違いを確かめる。 | 設計書309〜314行、337〜339行 | 層2 | A |
| PS-G07 | PS1 | 借用機の操作と作業機の処理の進行順。対局待ちの学習分岐を優先し、借用機での学習中も作業機の処理を進め、外部測定中は新しい測定を開始しない。 | 設計書200〜218行 | 層2 | A |
| PS-G08 | PS1 | 順位測定で片側を破棄した場合の両区間の記載。候補のみ破棄、対照のみ破棄、両方破棄を区別し、2敗と2勝の各仮定での区間と対照間の差を報告に残す。 | 設計書528〜529行、543行 | 層1 | A |
| PS-G09 | PS1 | 期限と予算の変更を拒否した際の不変性。タイムゾーンなし、現期限と同じかそれより前の期限、負数、非有限値、または複数項目のうち後続の項目だけが不正な入力を拒否した後も、保存ファイルと残額が元のまま保たれる。 | `docs/guides/loop.md:28,105-108` | 層1 | A |
| PS-G10 | PS1 | 確定ペアを持つ破損ディレクトリの保護。確定ペアが存在するのにメタデータを欠く場合に、既存記録を消さず調査待ちにする。 | テストの手引き54行、設計書688行、`scripts/loop/runner.py:1624-1633` | 層2 | A |
| PS-G11 | PS1 | 外部の測定が稼働している間の「空き待ち」（`waiting_for_machine`への遷移、解消後の再開、待機中の`STOP`や期限到来による中断）。`has_external_measurement_running`単体の検査はあるが、待機ループを通るテストがない。 | `docs/plans/unattended-improvement-loop.md:237, 488`、`scripts/loop/runner.py:863, 1388, 1461, 1605` |  | B |
| PS-G12 | PS1 | 長時間条件LTC（個別採否および`audit-overall-ltc`）がペア数上限で判定保留になったときに`--resume --target-pairs`で延長すること、およびシード区間幅（1,000,000ペア）を超過したときに調査待ちとして停止すること。 | `docs/plans/unattended-improvement-loop.md:394-398, 433`、`docs/guides/sprt.md:107-108`、`scripts/loop/runner.py:694-695, 747-751, 1813-1827` |  | B |
| PS-G13 | PS1 | 学習系列において、期限から追加対局（最大9時間）と終了時確認の見積もり時間を逆算し、新規の借用を停止して400ペアの追加対局へ移行すること。 | `docs/plans/unattended-improvement-loop.md:248-250, 575-577`、`scripts/loop/runner.py:1284-1288, 1395-1397` |  | B |
| PS-G14 | PS1 | 速度（`speed`）および整理（`cleanup`）の種別で既存テストを変更した改良案が、速度測定やスタックブランチへの積み上げの前に保留（`held`）になる。 | `docs/plans/unattended-improvement-loop.md:375`、`scripts/loop/runner.py:854-856` |  | B |
| PS-G15 | PS1 | 速度および整理の種別の終了時に`check_bench_unchanged.py --direct`が非0で終了したとき、調査待ち（`needs_investigation`）へ遷移して段階ゲートを抑止すること。 | `docs/plans/unattended-improvement-loop.md:520-522`、`scripts/loop/runner.py:986-989` |  | B |
| PS-G16 | PS1 | `params.rs`で既存の時間管理パラメータの宣言を変えずに追加行から`Time`パラメータの識別子を参照した場合の棄却と、`LoopRunner._check_proposal`からその検査が呼び出されること。 | `docs/plans/unattended-improvement-loop.md:362`、`scripts/loop/guards.py:67-70`、`scripts/loop/runner.py:463-467` |  | B |
| PS-G17 | PS2 | 学習機からの最終回収の本処理と削除条件（`rental.Remote`の`salvage_inventory`、`salvage`、`upload`）。稼働中の工程、検査和不一致、既存ファイルと異なる内容、または転送途中の失敗がある場合に未検証の成果物を確定しないこと、遠隔成果物内のシンボリックリンクを拒否すること、SHA-256が同一の既存ファイルの再受信を抑止すること、および送受信後にSHA-256が一致しない場合に例外を送出することを確かめる。`run_branch`の代替`salvage`だけでは本体を守れない。 | `docs/guides/alphazero-machines.md:247-249`、`docs/guides/alphazero-machines.md:235-240`、`docs/plans/unattended-improvement-loop.md:487, 508-512`、`scripts/vast/zero/test_vast_zero.py` | 層1 | A、B |
| PS-G18 | PS2 | 借用機での生成前照合の失敗。エンジンの異常終了、終端行の欠落、比較器の不合格、照合結果の受け取り失敗で最初のサイクルを起動しない。 | `docs/guides/alphazero-machines.md:194-196`、`docs/guides/alphazero-network-check.md:51-53,99-111` | 層1 | A |
| PS-G19 | PS2 | 学習機の借用期限と自己停止の設定。絶対期限、自己停止時刻、貸出期限の各々が最短になる入力で、作成先へ渡す予約内容、作業者へ渡す期限、期限切れ時の起動禁止を確かめる。 | `docs/plans/unattended-improvement-loop.md:558-563,570-572`、`docs/guides/alphazero-machines.md:236-239` | 層1 | A |
| PS-G20 | PS2 | SPSAの取得済み成果物が検査を通らない場合の保全（`fetch.validate_result`）。全反復がそろってもマニフェストが違う場合と`apply`（`minase spsa apply`）が失敗する場合に、調整機を削除（`destroy`）せず停止（`stop`）し、取得済みの記録を保持する。 | `scripts/vast/spsa/fetch.py:13-19,92-109`、`docs/guides/spsa.md:341-345`、`docs/guides/spsa.md:339-341`、`scripts/vast/spsa/fetch.py:14-19, 93-111` | 層2 | A、B |
| PS-G21 | PS2 | SPSAの再開用の写し（`sync_run`）を壊す入力の拒否。入力ファイルまたは保存先がシンボリックリンクである場合、不正なJSON、真偽値または重複した値の適用番号、空の`invocations.json`、および非整数の`application`を拒否し、既存の`run/`を保つ。 | `scripts/vast/spsa/sync_run.py:20-44,58-76`、`docs/guides/testing-minase-rules.md:54`、`scripts/vast/spsa/sync_run.py:28-43, 61-62` | 層2 | A、B |
| PS-G22 | PS2 | 学習条件を変更した再開時の教師集合の照合。学習後かつ世代記録前で中断し、リプレイバッファの世代数を変更したときに、異なる教師集合で学習済みの成果物を流用しない。 | `docs/guides/nnue-training-operations.md:112-117`、`scripts/vast/nnue/generation_chain.py:7-11,27-28` | 層1 | A |
| PS-G23 | PS2 | 生成機のCPU時間が欠落を挟んで停滞する場合。観測値が一定、`null`、同じ値の順になったときに10分の起点を更新しない。 | `scripts/vast/nnue/teacher_generation.py:79-82` | 層1 | A |
| PS-G24 | PS2 | 教師の回収時に統計が欠落する場合と転送全体の期限。終了コード0および24で転送量を読めない場合、3ディレクトリの転送中に時計が進む場合を確かめる。 | `scripts/vast/nnue/teacher_generation.py:61-64,102-104` | 層1 | A |
| PS-G25 | PS2 | SPSAの事前確認からの再開（`remote.execute`の`precheck`）。事前確認のマニフェストが存在し、異常0件で完了済みなら再実行を省き、再開が必要なら保存済みの同時対局数と持ち時間のまま`--resume`して本番へ引き継ぐ。 | `scripts/vast/spsa/remote.py:299-309,357-379`、`scripts/vast/spsa/remote.py:324-326, 372-383` | 層1 | A、B |
| PS-G26 | PS2 | TeacherGenerationの出品選択でCPU下限だけを破る事例。`cpu_cores`と実効コアの両方を255として、メモリその他の条件は満たす入力を追加する（既存の`cpu_cores=255`は実効コアとの一致も破る）。 | `scripts/vast/nnue/teacher_generation.py:36-38,217`、`scripts/vast/nnue/test_teacher_generation.py:1047` | 層1 | A |
| PS-G27 | PS2 | AlphaZeroサイクル実行器において、`BudgetedRemote.upload`と`download_many`の転送量を`TransferJournal`に計上し、上限超過時に終了コード`75`で停止すること（現行テストは単一ファイル用の`download`のみ）。 | `docs/plans/unattended-improvement-loop.md:508-512`、`scripts/vast/zero/cycle_worker.py:38-45`、`scripts/vast/zero/test_vast_zero.py` |  | B |
| PS-G28 | PS2 | AlphaZero借用機を扱う`run_branch`について、`common.create`の例外発生時に1台作成済みなら回収・削除へ引き継ぐこと、複数台存在する場合や照会不能時に予約を保持して通知すること、`self_stop`経過後も稼働中の場合に通知すること、および全サイクル完了時に台帳と成果物を確認すること。 | `docs/plans/unattended-improvement-loop.md:513-520, 534`、`rental.py:199-214`、`rental.py:345-346`、`rental.py:283-300`、`scripts/vast/zero/test_vast_zero.py` |  | B |
| PS-G29 | PS2 | SPSA取得器`fetch_loop`の、調整機が`frozen`になった場合または`running`のまま`deadline`を過ぎた場合に`common.stop`を送ってから最終取得へ進む分岐。 | `scripts/vast/spsa/fetch.py:13, 150-152`、`scripts/vast/spsa/test_spsa.py` |  | B |
| PS-G30 | PS2 | SPSA調整機`remote.resources`の、`lscpu --json`と`/proc/meminfo`およびcgroup v1/v2から物理コア数と実効メモリ上限を求める処理（既存テストではすべてモックされている）。 | `docs/guides/spsa.md:315-321`、`scripts/vast/spsa/remote.py:224-243`、`scripts/vast/spsa/test_spsa.py` |  | B |
| PS-G31 | PS2 | 共通処理である`common.ssh_address`における、SSHポート未割当の状態から待機して回復する処理、1〜65535の範囲外のポート番号の拒否、および照会中にインスタンスが消失した場合の`VastError`送出。 | `scripts/vast/common/common.py:310-325`、`scripts/vast/common/test_common.py` |  | B |
| PS-G32 | PS2 | NNUE連続生成`generation_chain.Children`の、タイムアウトおよび`finish()`時の`start_new_session=True`と`os.killpg`による子孫プロセス群の強制終了。 | `scripts/vast/nnue/generation_chain.py:76-123`、`scripts/vast/nnue/test_generation_chain.py` |  | B |
| PS-G33 | PS3 | 対局ワーカーの異常終了後の再開と送信の一貫性。再送上限を使い切ってワーカーが終了した後、次のワーカーが最新局面を確認するまで着手しない。 | `docs/adr/revoke-bot-searches-on-stream-disconnect-and-reconcile-uncertain-posts-via-gamefull.md:16-18`、`docs/plans/archived/lishogi-bot-bridge.md:168-169,233-240` |  | A |
| PS-G34 | PS3 | 着手・投了POSTの404、その他の4xx、挨拶失敗の区別。`GameSession`で、404は`GameFinished`、その他の4xxは即時`WorkerFault`、挨拶失敗は対局継続に分かれる。あわせてエンジンの予期せぬ終了（`on_engine_terminated`）、不正な`network_sha256`と不正な`bestmove`トークンの拒否、および時計なしの非通信対局での即時`QuarantineFault`を確かめる。 | `docs/plans/archived/lishogi-bot-bridge.md:167,258`、`docs/adr/revoke-bot-searches-on-stream-disconnect-and-reconcile-uncertain-posts-via-gamefull.md`、`session.py:390-392,495-498,517-518,531-537,551-554`、`tools/lishogi-bot/tests/unit/test_session.py` |  | A、B |
| PS-G35 | PS3 | 時計段階が切り替わった先読みの不採用。目減りが範囲内（250 ms以下）でも段階が違えば`ponderhit`を採用しない。 | `tools/lishogi-bot/lishogi_bot/clock.py:3-7,211`、`docs/adr/track-lishogi-byoyomi-phase-from-stopped-clocks-for-usi-time-conversion.md:18-24`、`clock.py:211`、`tools/lishogi-bot/tests/unit/test_clock.py` |  | A、B |
| PS-G36 | PS3 | 全体管理のHTTP 429待機と正常受信後のバックオフ解除。待機中の挑戦の取消し、待機後の送信再開、正常受信による再試行回数のリセットを確かめる。 | `docs/plans/archived/lishogi-bot-bridge.md:254-258,358` |  | A |
| PS-G37 | PS3 | 対局ログへの追記、秘密情報を出力しないこと、対局間の分離。異常応答を含む実際のログファイルを確認する。 | `docs/plans/archived/lishogi-bot-bridge.md:315-318`、`docs/guides/lishogi-bot.md:103` |  | A |
| PS-G38 | PS3 | 棋譜取得の再開時のデータ保護。出力と状態・状態の一時ファイルの衝突、別の出力に属する状態、保存済みの長さより短い出力を拒否し、既存の全ファイルを変更しない。 | `scripts/lishogi/fetch_lishogi_games.py:4-7,143-154`、`docs/guides/testing-minase-rules.md:54` |  | A |
| PS-G39 | PS3 | 棋譜選別の壊れたオブジェクトと着手列。`players`、各側、`user`がオブジェクトでない場合と、他条件を満たしても`moves`が文字列でない場合を拒否する。 | `scripts/lishogi/select_validation_games.py:57-65,111-112`、`scripts/lishogi/select_validation_games.py:57-60,109-110`、`scripts/lishogi/test_select_validation_games.py` |  | A、B |
| PS-G40 | PS3 | 速度比較の中央値、分解能、採否境界。4つの異なる既知の測定列で、親の中央値の幅と候補の増分が等しいときは「超えた」としない。 | `scripts/bench/bench_compare.py:4-10,157-168,257-268` |  | A |
| PS-G41 | PS3 | 親比較における実行の省略と全端点の照合（`check_groups`）。入力署名が同じコミットの実行を省き、複数の始点・終点のうち1件だけ違う場合を拒否し、不一致時に辺一覧を報告する。 | `docs/plans/archived/test-policy-enforcement.md:121-122,152-153,305`、`docs/guides/debugging.md:232-254`、`scripts/bench/check_bench_unchanged.py:213-246`、`scripts/bench/test_check_bench_unchanged.py` |  | A、B |
| PS-G42 | PS3 | 進捗図のCSVどうしの整合。CSVから読み込む際も、帯の片方だけの欠測、重複した測定、条件や検証データの不一致を拒否し、累計局面数が等しい複数サイクルの番号を併記する。 | `tools/train/progress/series_progress.py:91,154-166` |  | A |
| PS-G43 | PS3 | lishogi Botの全体管理を行う駆動ループ`run_bot`における、HTTP 429待機中の挑戦保留と取り消し、イベントストリームの4xx応答による異常終了と再接続、およびシャットダウン時の全ワーカーの停止・回収（`run_bot`/`_run_bot`を通すテストが1件もない）。 | `tools/lishogi-bot/lishogi_bot/runner.py:336-520`、`docs/guides/lishogi-bot.md:67-107`、`docs/plans/archived/lishogi-bot-bridge.md`、`tools/lishogi-bot/tests/unit/` |  | B |
| PS-G44 | PS3 | lishogi Botの挑戦判定`evaluate_challenge`の、許可速度区分の上限超過（`"tooSlow"`）、非連続または通信対局限定の設定での区分不一致（`"timeControl"`）、および加算・秒読みが下限未満の場合（`"tooFast"`）。 | `tools/lishogi-bot/lishogi_bot/challenge.py:55-76`、`docs/plans/archived/lishogi-bot-bridge.md`、`tools/lishogi-bot/tests/unit/test_challenge.py` |  | B |
| PS-G45 | PS3 | 速度・一致比較を行う`bench_compare.py`における、終端行`info string end`が欠落した場合の拒否、局面一覧の不一致と`depth`/`nodes`/`best`の不一致の検出、および交互測定の中央値とNPS幅による判定。 | `docs/guides/debugging.md:72-75`、`scripts/bench/bench_compare.py:1-26,75-79,123-166,258`、`docs/audits/test-audit-2026-12-02/python-scripts.md`、`scripts/bench/test_bench_compare.py` |  | B |
| PS-G46 | PS3 | CIの対象範囲を選択する`bench_ci_range.py`における、`release/*`以外の新規ブランチへのpushの拒否、および親コミットが2つでない不正なPRマージ形状の拒否。 | `docs/plans/archived/test-policy-enforcement.md`、`scripts/bench/bench_ci_range.py:20-27`、`scripts/bench/test_check_bench_unchanged.py` |  | B |
| PS-G47 | PS3 | lishogi棋譜収集を担う`fetch_lishogi_games.py`における、一時的な通信エラーが5回を超過した際の打ち切り、失敗の記録、および次のユーザーへの継続と、出力パスと状態パスの衝突拒否。 | `scripts/lishogi/fetch_lishogi_games.py:88-93,139-148`、`scripts/lishogi/test_fetch_lishogi_games.py` |  | B |
| PS-G48 | PS3 | リリース検査`release_checks.py`の`check-package-nets`サブコマンドで、`cargo package --list`失敗時に非ゼロ終了し、`--allow-dirty`を受け渡す。 | `docs/guides/release.md:175-182`、`scripts/release/release_checks.py:126-142`、`scripts/release/test_release_checks.py` |  | B |
