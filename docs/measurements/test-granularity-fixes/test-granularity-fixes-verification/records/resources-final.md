# 棋譜と測定記録のテストの資源

対象コミットは `6fc879561133aad616128ef226afe5749b2b34a8`、基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。
棋譜と測定記録の生成と再開を扱う11候補について、基点の72件で検査していた判断を受け持つテストを比較した。
対象コミットの測定対象は重複を除いて89件、成功は89件である。
1件の基点テストから複数の判断を分けた場合は、同じ基点を複数の行に対応させる。
異なる候補が同じテストを使うことがあるため、候補別の測定結果は90行である。
対応は [resource-targets.tsv](resource-targets.tsv)、測定値は [resources-final.tsv](resources-final.tsv) にある。

## 測り方

`docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/measure.py` を使った。
基点の値は `docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/baseline.tsv` にある。
`resource-targets.tsv` の先頭6列が測定対象で、続く2列が対応する基点のターゲットとテスト名である。
測定の入力には先頭6列だけを取り出し、同じ行を1つにまとめて渡す。
Rustは通常のテストプロファイルでビルドし、`--exact --test-threads=1` で1件ずつ実行した。
GC24はPythonの `unittest` でテストの完全名を指定した。
計時と最大常駐メモリには `/usr/bin/time -v` を、子プロセス、スレッド、およびファイル作成の操作には別実行の `strace` を用いた。
プロセス数は最初に起動したテスト自身を含まず、ファイル作成は `O_CREAT` を付けた `openat` の成功を数える。
実行時間は負荷で変わるため、合否には使わない。下表の各数値は「基点 → 対象コミット」と読む。

## 候補別の対応件数

| 候補 | 基点 | 対象コミット |
|---|---:|---:|
| GH17 | 3 | 3 |
| GH18 | 7 | 7 |
| GH19 | 5 | 5 |
| GH20 | 3 | 3 |
| GH21 | 7 | 10 |
| GH23 | 6 | 9 |
| GH24 | 9 | 13 |
| GH25 | 3 | 5 |
| GH26 | 9 | 11 |
| GH27 | 4 | 7 |
| GC24 | 16 | 17 |

## テスト別の測定値

| 候補 | 基点のテスト | 対象コミットのテスト | 最大常駐メモリ（MiB） | 経過秒 | 子プロセス | スレッド | ファイル作成操作 |
|---|---|---|---:|---:|---:|---:|---:|
| GH17 | `selfplay_gen::output::tests::config_mismatch_names_every_changed_field` | `selfplay_gen::output::tests::config_differences_report_every_changed_field` | 249.008 → 11.535 | 0.06 → 0.00 | 0 → 0 | 5 → 1 | 22 → 0 |
| GH17 | `selfplay_gen::output::tests::dirty_state_rejects_committed_resume_and_rewrites_without_chunks` | `selfplay_gen::output::tests::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 328.219 → 13.359 | 0.22 → 0.22 | 0 → 0 | 17 → 1 | 33 → 14 |
| GH17 | `selfplay_gen::output::tests::resume_compares_entire_external_network_files` | `selfplay_gen::output::tests::resume_rejects_changed_network_digest_without_writing` | 421.652 → 17.379 | 0.07 → 0.06 | 0 → 0 | 8 → 1 | 13 → 6 |
| GH18 | `selfplay_gen::output::tests::completed_chunks_skip_transposition_table_construction` | 同名 | 21.781 → 15.949 | 0.01 → 0.09 | 0 → 0 | 2 → 2 | 5 → 5 |
| GH18 | `selfplay_gen::output::tests::reassembled_teacher_matches_direct_writer_bytes` | `selfplay_gen::output::tests::fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks` | 725.516 → 21.895 | 0.18 → 0.13 | 0 → 0 | 17 → 3 | 10 → 9 |
| GH18 | `selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors` | 同名 | 22.199 → 19.832 | 0.02 → 0.18 | 0 → 0 | 4 → 4 | 12 → 12 |
| GH18 | `selfplay_gen::output::tests::reassembly_statistics_match_hand_counted_records` | 同名 | 24.586 → 19.887 | 0.01 → 0.07 | 0 → 0 | 2 → 3 | 7 → 7 |
| GH18 | `selfplay_gen::output::tests::rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics` | 同名 | 821.555 → 694.211 | 2.94 → 2.66 | 0 → 0 | 369 → 369 | 21 → 21 |
| GH18 | `selfplay_gen::output::tests::resume_regenerates_only_the_missing_chunk` | 同名 | 754.621 → 221.465 | 0.09 → 0.18 | 0 → 0 | 18 → 4 | 15 → 10 |
| GH18 | `selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism` | `selfplay_gen::output::tests::fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks` | 1040.070 → 21.895 | 0.24 → 0.13 | 0 → 0 | 25 → 3 | 33 → 9 |
| GH18 | `selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism` | `selfplay_gen::output::tests::real_workers_reproduce_missing_chunk_across_parallelism` | 1040.070 → 348.270 | 0.24 → 0.28 | 0 → 0 | 25 → 10 | 33 → 14 |
| GH19 | `selfplay_gen::generate::tests::generation_preserves_network_file_errors_without_output` | 同名 | 12.555 → 12.996 | 0.43 → 0.02 | 4 → 4 | 17 → 19 | 3 → 3 |
| GH19 | `selfplay_gen::generate::tests::generation_records_entire_network_file_checksum` | `selfplay_gen::generate::tests::generation_carries_external_digest_into_config_and_header` | 328.668 → 226.434 | 0.18 → 0.14 | 4 → 2 | 25 → 13 | 14 → 7 |
| GH19 | `eval::nnue::file::tests::decode_network_file_identifies_the_entire_fixture` | 同名 | 7.785 → 7.898 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH19 | `eval::nnue::file::tests::decode_network_file_preserves_format_errors` | 同名 | 5.926 → 5.695 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH19 | `eval::nnue::network::tests::format::roundtrips_and_dispatch_for_both_structures` | 同名 | 156.152 → 20.691 | 0.10 → 0.01 | 0 → 0 | 1 → 1 | 2 → 0 |
| GH20 | `zero_selfplay::tests::article_33_6_lishogi_rules_are_saved_in_mnsd_headers_and_config` | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 23.188 → 21.250 | 0.02 → 0.10 | 0 → 0 | 2 → 2 | 9 → 5 |
| GH20 | `zero_selfplay::tests::changed_or_missing_start_position_rejects_resume_without_rewriting_files` | `zero_selfplay::output::tests::resume_rejects_changed_or_missing_start_position_without_writes` | 23.426 → 18.332 | 0.02 → 0.11 | 0 → 0 | 2 → 1 | 12 → 8 |
| GH20 | `zero_selfplay::tests::start_position_is_saved_in_config_and_summary_with_cli_spelling` | `zero_selfplay::output::tests::saved_start_position_matches_cli_spelling_in_config_and_summary` | 22.949 → 20.312 | 0.03 → 0.22 | 0 → 0 | 3 → 1 | 18 → 12 |
| GH21 | `zero_selfplay::game::tests::a_searched_move_can_end_in_a_mate_in_three_win_for_the_next_side` | 同名 | 17.312 → 17.137 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::calibration_uses_each_sides_minimum_including_the_first_ten_positions` | 同名 | 16.816 → 13.461 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten` | `zero_selfplay::game::tests::resignation_calibration_is_selected_by_game_number` | 16.957 → 13.605 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten` | `zero_selfplay::game::tests::generated_resignation_does_not_record_a_played_move` | 16.957 → 18.855 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::every_tenth_game_disables_resignation_and_other_games_resign_at_ply_ten` | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 16.957 → 21.250 | 0.00 → 0.10 | 0 → 0 | 1 → 2 | 0 → 5 |
| GH21 | `zero_selfplay::game::tests::missing_side_in_calibration_is_a_typed_error` | 同名 | 16.902 → 16.938 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry` | 同名 | 17.328 → 17.207 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::game::tests::resignation_obeys_ply_threshold_and_approximation_boundaries` | 同名 | 15.559 → 15.664 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH21 | `zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk` | `zero_selfplay::output::tests::calibration_and_regular_chunk_counts_are_combined` | 27.246 → 15.473 | 0.07 → 0.10 | 0 → 0 | 5 → 1 | 22 → 4 |
| GH21 | `zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk` | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 27.246 → 21.250 | 0.07 → 0.10 | 0 → 0 | 5 → 2 | 22 → 5 |
| GH21 | `zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk` | `zero_selfplay::tests::resume_regenerates_only_missing_chunk_deterministically_across_parallelism` | 27.246 → 27.199 | 0.07 → 1.90 | 0 → 0 | 5 → 9 | 22 → 52 |
| GH21 | `zero_selfplay::tests::all_searches_and_resignations_are_recorded_in_one_training_file_per_chunk` | `zero_selfplay::game::tests::generated_resignation_does_not_record_a_played_move` | 27.246 → 18.855 | 0.07 → 0.00 | 0 → 0 | 5 → 1 | 22 → 0 |
| GH23 | `lishogi_import::validation::tests::failed_report_creation_removes_the_new_mnsd` | 同名 | 15.191 → 14.961 | 0.00 → 0.00 | 1 → 1 | 1 → 1 | 2 → 2 |
| GH23 | `lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number` | `lishogi_import::validation::tests::input_contract_reports_the_specific_field_and_line` | 15.660 → 12.266 | 0.00 → 0.00 | 8 → 0 | 1 → 1 | 16 → 0 |
| GH23 | `lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number` | `lishogi_import::validation::tests::duplicate_id_in_two_rows_reports_the_second_line` | 15.660 → 15.316 | 0.00 → 0.00 | 8 → 1 | 1 → 1 | 16 → 2 |
| GH23 | `existing_output_or_report_is_preserved_without_creating_the_other` | 同名 | 11.949 → 11.562 | 0.00 → 0.01 | 3 → 3 | 1 → 1 | 5 → 5 |
| GH23 | `invalid_input_contract_reports_line_and_removes_output` | 同名 | 17.430 → 14.363 | 0.00 → 0.01 | 2 → 2 | 1 → 1 | 2 → 2 |
| GH23 | `real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries` | 同名 | 17.531 → 17.094 | 0.02 → 0.02 | 3 → 3 | 1 → 1 | 3 → 3 |
| GH23 | `replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps` | `lishogi_import::validation::tests::replayed_result_matches_winner_reason_and_resignation` | 17.672 → 8.914 | 0.01 → 0.00 | 2 → 0 | 1 → 1 | 3 → 0 |
| GH23 | `replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps` | `two_accepted_games_keep_order_and_have_no_gap_after_exclusion` | 17.672 → 16.875 | 0.01 → 0.01 | 2 → 2 | 1 → 1 | 3 → 3 |
| GH23 | `replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps` | `actual_replay_distinguishes_illegal_moves_from_moves_after_game_end` | 17.672 → 16.988 | 0.01 → 0.01 | 2 → 2 | 1 → 1 | 3 → 3 |
| GH24 | `spsa_runner::tests::apply_accepts_a_table_range_containing_the_session_range` | `spsa_runner::apply::tests::table_bounds_may_equal_or_contain_session_bounds` | 16.445 → 9.617 | 0.24 → 0.00 | 0 → 0 | 1 → 1 | 7 → 0 |
| GH24 | `spsa_runner::tests::apply_changes_only_default_literals_and_preserves_all_session_files` | 同名 | 16.301 → 16.234 | 0.06 → 0.54 | 0 → 0 | 1 → 1 | 8 → 8 |
| GH24 | `spsa_runner::tests::apply_parses_actual_search_parameter_table_and_valid_defaults` | 同名 | 11.531 → 11.383 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH24 | `spsa_runner::tests::apply_preserves_indentation_trailing_space_and_crlf` | 同名 | 16.434 → 17.023 | 0.06 → 0.12 | 0 → 0 | 1 → 1 | 7 → 7 |
| GH24 | `spsa_runner::tests::apply_preserves_source_and_existing_temporary_file_on_write_failure` | 同名 | 14.398 → 16.727 | 0.08 → 0.12 | 0 → 0 | 1 → 1 | 7 → 7 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::apply::tests::table_requires_exactly_one_complete_invocation` | 16.258 → 11.449 | 0.11 → 0.00 | 0 → 0 | 1 → 1 | 26 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::apply::tests::table_rejects_duplicate_parameter_names` | 16.258 → 9.367 | 0.11 → 0.00 | 0 → 0 | 1 → 1 | 26 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::apply::tests::table_bounds_may_equal_or_contain_session_bounds` | 16.258 → 9.617 | 0.11 → 0.00 | 0 → 0 | 1 → 1 | 26 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::apply::tests::table_start_matches_session_before_rounding` | 16.258 → 9.523 | 0.11 → 0.00 | 0 → 0 | 1 → 1 | 26 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::apply::tests::every_session_parameter_must_be_declared_in_the_table` | 16.258 → 9.855 | 0.11 → 0.00 | 0 → 0 | 1 → 1 | 26 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_invalid_tables_without_writing` | `spsa_runner::tests::rejected_table_leaves_source_bytes_unchanged` | 16.258 → 16.711 | 0.11 → 0.12 | 0 → 0 | 1 → 1 | 26 → 8 |
| GH24 | `spsa_runner::tests::apply_rejects_unrecognized_table_lines_without_writing` | `spsa_runner::apply::tests::invalid_table_lines_report_their_line_and_text` | 16.238 → 9.586 | 0.06 → 0.00 | 0 → 0 | 1 → 1 | 20 → 0 |
| GH24 | `spsa_runner::tests::apply_rejects_unrecognized_table_lines_without_writing` | `spsa_runner::tests::rejected_table_leaves_source_bytes_unchanged` | 16.238 → 16.711 | 0.06 → 0.12 | 0 → 0 | 1 → 1 | 20 → 8 |
| GH24 | `spsa_runner::tests::apply_reports_and_preserves_parameters_not_in_session` | 同名 | 16.121 → 16.648 | 0.08 → 0.13 | 0 → 0 | 1 → 1 | 7 → 7 |
| GH24 | `spsa_runner::tests::apply_rounds_half_values_away_from_zero_including_negative_values` | 同名 | 16.145 → 16.582 | 0.20 → 0.41 | 0 → 0 | 1 → 1 | 21 → 21 |
| GH25 | `spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change` | `spsa_runner::engine::tests::restored_commit_identity_does_not_require_the_same_binary_digest` | 15.332 → 9.258 | 0.11 → 0.00 | 9 → 0 | 4 → 1 | 54 → 0 |
| GH25 | `spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change` | `spsa_runner::engine::tests::rebuilt_commit_notice_depends_on_session_start_digest` | 15.332 → 9.410 | 0.11 → 0.00 | 9 → 0 | 4 → 1 | 54 → 0 |
| GH25 | `spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change` | `spsa_runner::tests::cached_rebuilt_commit_emits_notice_on_stderr` | 15.332 → 15.090 | 0.11 → 0.12 | 9 → 7 | 4 → 3 | 54 → 51 |
| GH25 | `spsa_runner::tests::resume_commit_identity_includes_hash_arguments_and_working_directory` | 同名 | 11.184 → 11.273 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH25 | `spsa_runner::tests::resume_rejects_changed_engine_hash_and_working_directory_without_appending` | 同名 | 17.129 → 17.426 | 0.29 → 0.39 | 0 → 0 | 1 → 1 | 8 → 8 |
| GH26 | `match_runner::summary::tests::recorded_gsprt_hypotheses_and_error_rates_control_statistics` | 同名 | 9.246 → 9.164 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH26 | `harness::engine::tests::absent_illegal_and_terminal_predictions_do_not_start_ponder` | 同名 | 11.414 → 11.281 | 0.12 → 0.10 | 7 → 7 | 8 → 8 | 0 → 0 |
| GH26 | `harness::engine::tests::both_engines_ponder_hit_and_stop_on_resignation` | 同名 | 11.477 → 11.469 | 0.12 → 0.11 | 2 → 2 | 3 → 3 | 0 → 0 |
| GH26 | `harness::engine::tests::predictions_are_saved_when_ponder_is_disabled` | 同名 | 11.289 → 11.281 | 0.03 → 0.02 | 2 → 2 | 3 → 3 | 0 → 0 |
| GH26 | `gsprt_records_hypotheses_and_uses_them_for_each_llr` | `match_runner::summary::tests::completed_pairs_use_recorded_hypotheses_for_each_llr` | 23.434 → 11.664 | 0.08 → 0.00 | 15 → 0 | 16 → 1 | 13 → 0 |
| GH26 | `gsprt_records_hypotheses_and_uses_them_for_each_llr` | `non_default_hypotheses_reach_manifest_and_statistics_output` | 23.434 → 22.875 | 0.08 → 0.43 | 15 → 7 | 16 → 8 | 13 → 9 |
| GH26 | `gsprt_records_hypotheses_and_uses_them_for_each_llr` | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | 23.434 → 23.180 | 0.08 → 0.17 | 15 → 7 | 16 → 6 | 13 → 15 |
| GH26 | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | 同名 | 209.504 → 23.180 | 0.27 → 0.17 | 7 → 7 | 6 → 6 | 15 → 15 |
| GH26 | `ponder_resume_replays_all_counts` | `match_runner::replay::tests::ponder_summary_includes_pre_resume_pairs` | 209.512 → 18.023 | 0.42 → 0.00 | 10 → 0 | 11 → 1 | 14 → 5 |
| GH26 | `ponder_resume_replays_all_counts` | `resume_reports_ponder_counts_from_both_saved_pairs` | 209.512 → 16.523 | 0.42 → 0.00 | 10 → 1 | 11 → 1 | 14 → 8 |
| GH26 | `resume_records_only_invocations_that_execute_games` | 同名 | 209.551 → 23.652 | 0.54 → 0.16 | 15 → 10 | 11 → 6 | 24 → 16 |
| GH26 | `resume_uses_recorded_hypotheses_and_restores_command_defaults` | 同名 | 23.555 → 23.457 | 0.22 → 0.23 | 17 → 17 | 17 → 17 | 100 → 100 |
| GH27 | `match_report::report::tests::report_rejects_old_versions_before_decoding_new_fields` | 同名 | 12.160 → 12.152 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 6 → 6 |
| GH27 | `match_runner::storage::tests::ponder_manifest_and_prediction_fields_are_required` | 同名 | 12.863 → 12.812 | 0.00 → 0.00 | 0 → 0 | 1 → 1 | 0 → 0 |
| GH27 | `match_runner::storage::tests::resume_rejects_old_versions_before_decoding_new_fields_without_writes` | 同名 | 15.367 → 12.543 | 0.17 → 0.00 | 0 → 0 | 1 → 1 | 18 → 15 |
| GH27 | `old_manifests_and_missing_engine_fields_are_rejected_without_writes` | `match_runner::storage::tests::resume_rejects_missing_required_engine_fields` | 13.184 → 13.605 | 0.01 → 0.00 | 6 → 0 | 1 → 1 | 11 → 11 |
| GH27 | `old_manifests_and_missing_engine_fields_are_rejected_without_writes` | `match_report::report::tests::report_rejects_missing_required_engine_fields` | 13.184 → 13.367 | 0.01 → 0.00 | 6 → 0 | 1 → 1 | 11 → 8 |
| GH27 | `old_manifests_and_missing_engine_fields_are_rejected_without_writes` | `resume_cli_rejects_invalid_manifest_without_writes` | 13.184 → 12.918 | 0.01 → 0.00 | 6 → 1 | 1 → 1 | 11 → 7 |
| GH27 | `old_manifests_and_missing_engine_fields_are_rejected_without_writes` | `report_cli_rejects_invalid_manifest_without_writes` | 13.184 → 12.547 | 0.01 → 0.00 | 6 → 1 | 1 → 1 | 11 → 6 |
| GC24 | `test_select_validation_games.SelectionTests.test_all_ten_filters_and_first_reason_priority` | `test_select_validation_games.SelectionDecisionTests.test_all_ten_filters_report_their_reason` | 21.637 → 21.406 | 0.08 → 0.05 | 1 → 0 | 0 → 0 | 37 → 0 |
| GC24 | `test_select_validation_games.SelectionTests.test_all_ten_filters_and_first_reason_priority` | `test_select_validation_games.SelectionDecisionTests.test_exclusion_uses_inclusive_minimum_rating_and_plies` | 21.637 → 21.355 | 0.08 → 0.04 | 1 → 0 | 0 → 0 | 37 → 0 |
| GC24 | `test_select_validation_games.SelectionTests.test_all_ten_filters_and_first_reason_priority` | `test_select_validation_games.SelectionTests.test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 21.637 → 21.418 | 0.08 → 0.08 | 1 → 1 | 0 → 0 | 37 → 4 |
| GC24 | `test_select_validation_games.SelectionTests.test_bot_accounts_apply_before_and_after_titles_without_changing_priority` | `test_select_validation_games.SelectionTests.test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 21.527 → 21.418 | 0.05 → 0.08 | 0 → 1 | 0 → 0 | 7 → 4 |
| GC24 | `test_select_validation_games.SelectionTests.test_cap_follows_seeded_id_order_for_both_players` | 同名 | 22.430 → 22.340 | 0.04 → 0.05 | 0 → 0 | 0 → 0 | 7 → 7 |
| GC24 | `test_select_validation_games.SelectionTests.test_duplicate_game_id_and_invalid_user_id_are_errors_even_on_excluded_rows` | 同名 | 21.484 → 21.387 | 0.04 → 0.06 | 0 → 0 | 0 → 0 | 5 → 5 |
| GC24 | `test_select_validation_games.SelectionTests.test_empty_game_id_or_game_id_with_whitespace_is_an_input_error` | 同名 | 21.566 → 21.637 | 0.04 → 0.06 | 0 → 0 | 0 → 0 | 13 → 13 |
| GC24 | `test_select_validation_games.SelectionTests.test_empty_input_has_zero_counts_and_a_hash` | 同名 | 21.543 → 21.453 | 0.04 → 0.04 | 0 → 0 | 0 → 0 | 4 → 4 |
| GC24 | `test_select_validation_games.SelectionTests.test_existing_output_or_report_is_unchanged` | 同名 | 21.566 → 21.422 | 0.13 → 0.16 | 3 → 3 | 0 → 0 | 6 → 6 |
| GC24 | `test_select_validation_games.SelectionTests.test_failed_report_creation_removes_created_output` | 同名 | 21.379 → 21.434 | 0.08 → 0.08 | 1 → 1 | 0 → 0 | 3 → 3 |
| GC24 | `test_select_validation_games.SelectionTests.test_final_line_without_lf_is_an_input_error_even_if_excluded` | 同名 | 21.344 → 21.371 | 0.11 → 0.05 | 0 → 0 | 0 → 0 | 5 → 5 |
| GC24 | `test_select_validation_games.SelectionTests.test_game_ids_allow_characters_outside_unicode_white_space` | 同名 | 21.621 → 21.562 | 0.09 → 0.04 | 0 → 0 | 0 → 0 | 4 → 4 |
| GC24 | `test_select_validation_games.SelectionTests.test_i32_rating_boundaries_are_valid_input` | `test_select_validation_games.SelectionDecisionTests.test_i32_rating_boundaries_are_valid_input` | 21.402 → 21.438 | 0.05 → 0.04 | 0 → 0 | 0 → 0 | 4 → 0 |
| GC24 | `test_select_validation_games.SelectionTests.test_invalid_json_and_missing_arguments_report_one_line` | 同名 | 21.371 → 21.434 | 0.14 → 0.12 | 2 → 2 | 0 → 0 | 6 → 6 |
| GC24 | `test_select_validation_games.SelectionTests.test_invalid_rating_is_checked_before_exclusion` | 同名 | 21.461 → 21.438 | 0.05 → 0.05 | 0 → 0 | 0 → 0 | 4 → 4 |
| GC24 | `test_select_validation_games.SelectionTests.test_missing_and_null_players_ratings_and_ai_precedence` | `test_select_validation_games.SelectionDecisionTests.test_exclusion_preserves_first_reason_and_null_precedence` | 21.711 → 21.008 | 0.05 → 0.04 | 0 → 0 | 0 → 0 | 37 → 0 |
| GC24 | `test_select_validation_games.SelectionTests.test_non_integer_and_out_of_i32_range_ratings_are_input_errors` | 同名 | 21.605 → 21.387 | 0.04 → 0.05 | 0 → 0 | 0 → 0 | 19 → 19 |
| GC24 | `test_select_validation_games.SelectionTests.test_original_bytes_sorted_output_and_every_report_field` | 同名 | 21.738 → 21.594 | 0.05 → 0.04 | 0 → 0 | 0 → 0 | 4 → 4 |

## 対局を準備しない検査

GH17の拒否は確定済みの設定と教師ファイル、GH20の拒否は設定と完成済みの塊を置いてから判定に入る。
GH18の固定塊の再結合は生成器を呼ばない。
欠番の再生成では欠けた1局だけを生成し、前後の確定塊を保持する。
新規生成から別の並列度で再開する経路は、これらと別に短い対局で確かめる。
GH26の逐次検定は固定の完了ペアを取り込み、再開時の中間行も保存済みのペアだけで確かめる。
非既定仮説の新規CLIの代表ではUSIを話す代替プロセスを起動するが、両局とも最初の応答が投了なので着手はない。
