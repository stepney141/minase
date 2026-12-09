# フェーズ0の基点におけるテストの資源

設計書「テストを判断のある段で検査する形に直す」の4範囲で、直す前のテストが使う資源を個別に測った。
基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。
対応表の69候補、354行を測定し、重複を除いた331件中331件で計時とトレースの両方が通った。
テストなしは0件、失敗は0件だった。
候補ごとの値は [baseline.tsv](baseline.tsv)、テストとの対応と測定方法は [README.md](README.md) にある。

## 測定条件

20論理CPUのLinuxで測定した。ツールはRust 1.100.0、GNU time 1.10、strace 7.3、Python 3.14.10を使った。
標準のテストプロファイルで `CARGO_BUILD_JOBS=3`、`nice -n 10 cargo test --no-run` を既定と `search-stats,tuning` の構成ごとに1回実行した。
時間と最大常駐メモリは `/usr/bin/time -v` で取り、プロセス、スレッド、ファイル作成操作は別の起動を `strace -f` で観測した。
ファイルの値は成功した `O_CREAT` 付き `openat` の回数であり、プロセスの値はテストと子孫によるスレッド以外の生成成功の回数である。
最初のテストプロセスと `execve` は数えていない。
時間は負荷の影響を受けるため参考値である。

```text
開始: 02:21:25 up 5 days, 18:18,  4 users,  load average: 24.77, 22.66, 23.24
終了: 02:24:54 up 5 days, 18:21,  4 users,  load average: 22.88, 22.88, 23.23
```

## 範囲ごとの集計

同じテストの複数候補への対応は、同一範囲内では1件とした。
全範囲の行では範囲をまたぐ重複も除いた。
最大RSSの合計は個別のピークの和で、同時に使ったメモリ量ではない。

| 範囲 | 候補 | 成功数／対象数 | 最大RSSの最大 (MB) | 最大RSSの合計 (MB) | 経過秒の合計 | プロセスの合計 | スレッドの合計 | ファイル作成操作の合計 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| プロトコルのセッションと診断 | 22 | 109／109 | 926.637 | 28586.125 | 25.28 | 88 | 999 | 30 |
| 探索、評価、局面の演算 | 22 | 114／114 | 883.426 | 12214.315 | 16.19 | 28 | 272 | 2 |
| 棋譜と測定記録の生成と再開 | 11 | 72／72 | 1040.070 | 6514.866 | 9.07 | 124 | 631 | 813 |
| Rustの学習器 | 14 | 39／39 | 1509.281 | 4055.948 | 49.00 | 5 | 457 | 5197 |
| 全範囲 | 69 | 331／331 | 1509.281 | 50511.223 | 99.30 | 245 | 2356 | 6042 |

## 最大RSSの上位10件

| 順位 | 候補 | テスト | 最大RSS (MB) |
| ---: | --- | --- | ---: |
| 1 | GC02 | `nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` | 1509.281 |
| 2 | GH18 | `selfplay_gen::output::tests::short_and_empty_chunks_resume_across_parallelism` | 1040.070 |
| 3 | GH13 | `diagnostic_runtime_failure_ends_the_process` | 926.637 |
| 4 | GS01 | `search::alphabeta::tests::capture_history::changed_worker_count_uses_decayed_initial_history` | 883.426 |
| 5 | GH18 | `selfplay_gen::output::tests::rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics` | 821.555 |
| 6 | GH18 | `selfplay_gen::output::tests::resume_regenerates_only_the_missing_chunk` | 754.621 |
| 7 | GH18 | `selfplay_gen::output::tests::reassembled_teacher_matches_direct_writer_bytes` | 725.516 |
| 8 | GP02、GH05、GH07 | `protocol::usi::tests::history::history_carry_usi_clears_new_games_accepted_settings_and_changed_threads` | 711.727 |
| 9 | GH04 | `protocol::cecp::tests::move_now_and_queued_commands_complete_in_order` | 690.859 |
| 10 | GH07 | `protocol::usi::tests::draw_value_r1_clears_tables_only_when_an_accepted_value_changes` | 675.719 |

## プロセスを生成したテスト

37件が1回以上プロセスを生成した。

| 候補 | パッケージ／ターゲット | テスト | プロセス数 |
| --- | --- | --- | ---: |
| GP07、GS07、GS16 | `minase/lib` | `search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process` | 28 |
| GH01 | `minase/lib` | `harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations` | 23 |
| GH26 | `minase/test:match_runner` | `resume_uses_recorded_hypotheses_and_restores_command_defaults` | 17 |
| GH26 | `minase/test:match_runner` | `gsprt_records_hypotheses_and_uses_them_for_each_llr` | 15 |
| GH26 | `minase/test:match_runner` | `resume_records_only_invocations_that_execute_games` | 15 |
| GH04 | `minase/test:match_runner` | `minase_cecp_match_is_failure_free_and_matches_usi` | 12 |
| GH02 | `minase/lib` | `harness::engine::network_tests::play_game_returns_network_errors_instead_of_forfeits_for_both_sides_and_null_changes` | 11 |
| GH02 | `minase/bin:minase` | `match_runner::resume::tests::restore_requires_each_network_checksum_to_match_its_saved_value` | 10 |
| GH26 | `minase/test:match_runner` | `ponder_resume_replays_all_counts` | 10 |
| GH25 | `minase/bin:minase` | `spsa_runner::tests::resume_accepts_rebuilt_commit_and_notifies_only_on_digest_change` | 9 |
| GH23 | `minase/bin:minase` | `lishogi_import::validation::tests::invalid_input_has_the_specific_cause_and_line_number` | 8 |
| GH01 | `minase/lib` | `harness::engine::probe::tests::probe_rejects_declarations_that_cannot_validate_the_requested_value` | 8 |
| GH26 | `minase/lib` | `harness::engine::tests::absent_illegal_and_terminal_predictions_do_not_start_ponder` | 7 |
| GH26 | `minase/test:match_runner` | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | 7 |
| GH02 | `minase/lib` | `harness::engine::network_tests::initialization_rejects_duplicate_and_malformed_checksums_including_uppercase` | 6 |
| GH27 | `minase/test:match_runner` | `old_manifests_and_missing_engine_fields_are_rejected_without_writes` | 6 |
| GH01 | `minase/test:match_runner` | `usi_option_probe_rejects_invalid_requests_before_initialization` | 6 |
| GH03 | `minase/lib` | `harness::engine::tests::cecp_initialization_sends_ruleset_only_when_declared` | 5 |
| GH19 | `minase/bin:minase` | `selfplay_gen::generate::tests::generation_preserves_network_file_errors_without_output` | 4 |
| GH19 | `minase/bin:minase` | `selfplay_gen::generate::tests::generation_records_entire_network_file_checksum` | 4 |
| GC29 | `minase-trainer/test:train_cli` | `layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input` | 4 |
| GH02 | `minase/lib` | `harness::engine::network_tests::only_successful_readyok_can_mean_no_checksum_and_spsa_probe_stops_at_handshake` | 3 |
| GH23 | `minase/test:lishogi_validation` | `existing_output_or_report_is_preserved_without_creating_the_other` | 3 |
| GH23 | `minase/test:lishogi_validation` | `real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries` | 3 |
| GC24 | `python/test_select_validation_games` | `test_select_validation_games.SelectionTests.test_existing_output_or_report_is_unchanged` | 3 |
| GH26 | `minase/lib` | `harness::engine::tests::both_engines_ponder_hit_and_stop_on_resignation` | 2 |
| GH03 | `minase/lib` | `harness::engine::tests::cecp_options_preflight_and_initialization_synchronize_before_returning` | 2 |
| GH26 | `minase/lib` | `harness::engine::tests::predictions_are_saved_when_ponder_is_disabled` | 2 |
| GH23 | `minase/test:lishogi_validation` | `invalid_input_contract_reports_line_and_removes_output` | 2 |
| GH23 | `minase/test:lishogi_validation` | `replay_exclusions_keep_input_order_and_accepted_numbers_have_no_gaps` | 2 |
| GC24 | `python/test_select_validation_games` | `test_select_validation_games.SelectionTests.test_invalid_json_and_missing_arguments_report_one_line` | 2 |
| GH23 | `minase/bin:minase` | `lishogi_import::validation::tests::failed_report_creation_removes_the_new_mnsd` | 1 |
| GH13 | `minase/test:debugging_tools` | `diagnostic_runtime_failure_ends_the_process` | 1 |
| GH04 | `minase/test:search_cli` | `cecp_rejects_mcts_at_startup` | 1 |
| GC05 | `minase-trainer/test:train_cli` | `cpu_records_initial_validation_planned_updates_and_tatara_export` | 1 |
| GC24 | `python/test_select_validation_games` | `test_select_validation_games.SelectionTests.test_all_ten_filters_and_first_reason_priority` | 1 |
| GC24 | `python/test_select_validation_games` | `test_select_validation_games.SelectionTests.test_failed_report_creation_removes_created_output` | 1 |

## 5件を測り直した結果

[repeat-targets.tsv](repeat-targets.tsv) を使い、同じスクリプトで同じ5件を2回測った。
すべて成功し、最大RSSの差は0.168 MB以下だった。プロセス数とファイル作成操作数は全件で一致した。

| 候補 | テスト | 最大RSS 1回目 (MB) | 最大RSS 2回目 (MB) | 差 (MB) | プロセス数 | ファイル作成操作数 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| GP01 | `protocol::usi::tests::threads_accepts_boundaries_and_rejects_invalid_values` | 434.941 | 434.773 | 0.168 | 0 | 0 |
| GH01 | `harness::engine::probe::tests::probe_validates_requested_values_against_usi_declarations` | 9.566 | 9.566 | 0.000 | 23 | 0 |
| GS09 | `search::alphabeta::tests::stats::best_move_rank_histogram_counts_each_bucket_and_research_calls` | 200.004 | 200.098 | 0.094 | 0 | 0 |
| GC24 | `test_select_validation_games.SelectionTests.test_all_ten_filters_and_first_reason_priority` | 21.598 | 21.496 | 0.102 | 1 | 37 |
| GC01 | `epochs_preserve_records_across_bucket_and_batch_boundaries` | 22.402 | 22.238 | 0.164 | 0 | 4130 |

各回の実測は [repeat-1.tsv](repeat-1.tsv) と [repeat-2.tsv](repeat-2.tsv) にある。
