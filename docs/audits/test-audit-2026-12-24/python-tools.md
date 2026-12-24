# `tools/train/`のPythonのテストの候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、`tools/train/`のPythonのテストの範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
テスト数は、Rustではソースコード上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。
監査はこの範囲を次の2つに分けて行った。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| PT1 | AlphaZero型の学習の道具tools/train/zero/のテストのうち、test_runner、test_rl、test_replay_buffer、test_external | 189→190 |
| PT2 | tools/train/zero/のテストの残り | 196→201 |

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
| A PT1-01 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_vast_resumes_colab_checkpoint_without_repeating_completed_generation` | 本番コードの疑い |
| A PT1-02 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_completed_training_on_nas_rejects_changed_lr_before_cycle_record`、`test_completed_training_on_remote_rejects_changed_lr_before_cycle_record`、`test_completed_training_without_remote_job_rejects_changed_lr_before_cycle_record`ほか1件 | 適用 |
| A PT1-03 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_two_cycles_record_provenance_checks_cost_and_immutable_networks` | 適用 |
| A PT1-04 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_calibration_survives_resume_after_committed_chunks`、`test_calibration_survives_resume_after_generation`、`test_calibration_survives_resume_after_training` | 適用 |
| A PT1-05 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_complete_cycle_records_spans_and_one_clock_per_monitored_job`、`test_wait_returns_exit_code_within_one_poll_after_process_ends` | 適用 |
| A PT1-06 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_remote_call_trace_records_each_retry_and_appends`、`test_timed_out_call_trace_records_null_returncode` | 適用 |
| A PT1-07 | 補強または書き直し | `tools/train/zero/tests/test_replay_buffer.py`の`test_selected_positions_exclude_validation_and_keep_only_latest_validation` | 適用 |
| A PT1-08 | 補強または書き直し | `tools/train/zero/tests/test_replay_buffer.py`の`test_latest_with_no_training_positions_and_invalid_sampling_ranges_raise`、`test_latest_without_training_positions_is_rejected_before_replay`、`test_sampling_rejects_invalid_counts_totals_and_seeds` | 適用 |
| A PT1-09 | 補強または書き直し | `tools/train/zero/tests/test_replay_buffer.py`の`test_sigkill_resume_matches_uninterrupted_training`、`test_resume_can_change_world_size_and_replay_threads` | 適用 |
| A PT1-10 | 補強または書き直し | `tools/train/zero/tests/test_external.py`の`test_cli_records_provenance_and_does_not_modify_checkpoint`、`test_elapsed_seconds_include_input_and_aggregation_but_exclude_json_output` | 適用 |
| A PT1-11 | 補強または書き直し | `tools/train/zero/tests/test_external.py`の`test_external_eval_reports_cuda_unavailable_after_parsing`、`tools/train/zero/tests/test_replay_buffer.py`の`test_new_training_requires_latest_data`、`tools/train/zero/tests/test_rl.py`の`test_missing_ledger_is_not_created`、`test_all_ledger_arguments_are_required`、`test_summary_argument_is_required_and_files_must_be_readable_json`、`tools/train/zero/tests/test_runner.py`の`test_vast_arguments_require_instance_deadline_duration_and_threads_per_gpu`、`test_start_position_and_seed_offset_reject_invalid_options_and_cli_values`、`test_cp_per_logit_rejects_nonpositive_and_nonfinite_values`ほか1件 | 適用 |
| A PT1-12 | 補強または書き直し | `tools/train/zero/tests/test_external.py`の`test_external_eval_requires_its_arguments`、`test_external_eval_accepts_only_cpu_and_cuda_device_names`、`tools/train/zero/tests/test_rl.py`の`test_malformed_lines_are_rejected_without_writing`、`test_duplicate_existing_names_and_broken_later_lines_are_rejected` | 適用 |
| A PT1-13 | 統合 | `tools/train/zero/tests/test_runner.py`の`test_detached_start_redirects_all_streams_and_records_exit_after_failure`、`test_detached_job_records_clock_at_start_and_end_for_success_and_failure` | 適用 |
| B PT1-01 | 補強または書き直し | `tools/train/zero/tests/test_rl.py`の`test_existing_fields_are_validated_before_registration` | 適用 |
| B PT1-02 | 補強または書き直し | `tools/train/zero/tests/test_runner.py`の`test_training_uses_four_processes_and_floors_replay_threads_for_new_and_resumed_cycles`、`test_branch_training_uses_only_its_checkpoint_and_the_explicit_initial_cycle` | 適用 |
| A PT2-01 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_constant_single_pass_all_decay_matches_single_group_sgd_reference` | 適用 |
| A PT2-02 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_cosine_resets_t_next_cycle_and_resume_matches_uninterrupted`、`test_multipass_training_and_sigkill_resume_match_uninterrupted`、`test_weights_target_preserves_zero_weight_decay_across_sigkill_resume` | 適用 |
| A PT2-03 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_runner_forwards_options_records_logs_and_rejects_mismatched_saved_training_config`、`test_runner_forwards_training_options_and_records_them_in_logs`、`test_existing_training_summary_with_mismatched_options_is_rejected`ほか1件 | 適用 |
| A PT2-04 | 補強または書き直し | `tools/train/zero/tests/test_lr_schedule.py`の`test_learning_rate_before_at_and_after_warmup`、`tools/train/zero/tests/test_training_options.py`の`test_cosine_formula_at_start_quarter_midpoint_three_quarter_end_single_step_and_warmup` | 適用 |
| A PT2-05 | 補強または書き直し | `tools/train/zero/tests/test_lr_schedule.py`の`test_each_optimizer_group_has_scheduled_lr_at_step` | 適用 |
| A PT2-06 | 補強または書き直し | `tools/train/zero/tests/test_batch_assignment.py`の`test_momentum_and_loss_averages_include_each_update_across_saves` | 適用 |
| A PT2-07 | 補強または書き直し | `tools/train/zero/tests/test_fabric.py`の`test_both_ranks_clip_the_synchronized_gradient_to_the_same_limit` | 適用 |
| A PT2-08 | 補強または書き直し | `tools/train/zero/tests/test_fabric.py`の`test_only_rank_zero_computes_provenance` | 適用 |
| A PT2-09 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_summary_contains_three_final_diagnostics_and_loading_rss` | 適用 |
| A PT2-10 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_training_cli_reports_one_error_line_and_exits_one`、`test_invalid_data_lists_report_filename_and_one_error_line` | 適用 |
| A PT2-11 | 補強または書き直し | `tools/train/zero/tests/test_cli.py`の`test_samples_parses_latest_and_positive_integers`、`tools/train/zero/tests/test_fabric.py`の`test_batch_is_divisible_by_microbatch_before_loading`、`test_microbatch_count_is_divisible_by_world_size`、`tools/train/zero/tests/test_training_options.py`の`test_integer_samples_rejects_sample_multiplier_other_than_one` | 一部適用 |
| A PT2-12 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_resume_compares_original_path_strings`、`test_resume_checks_each_file_size_and_position_counts`、`test_resume_checks_both_saved_sampling_records` | 残件 |
| A PT2-13 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_sampling_digest_preserves_seed_and_selection_order`、`test_counts_exclude_the_tail_and_old_validation`、`test_data_order_digest_preserves_each_global_batch_in_order` | 残件 |
| A PT2-14 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_final_diagnostic_sets_use_the_selected_game_occurrences`、`test_file_provenance_preserves_argument_path_and_source_metadata`、`test_cpu_environment_records_the_actual_versions_and_machine` | 残件 |
| A PT2-15 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_resume_keeps_the_recorded_content_hash` | 適用 |
| A PT2-16 | 補強または書き直し | `tools/train/zero/tests/test_train.py`の`test_legacy_checkpoint_without_samples_cannot_resume`、`tools/train/zero/tests/test_training_options.py`の`test_resume_rejects_options_on_cli_and_requires_them_in_checkpoint_config`、`test_resume_rejects_training_options_on_the_cli`、`test_resume_rejects_missing_training_options_without_writing` | 適用 |
| A PT2-17 | 判断保留 | `tools/train/zero/tests/test_train.py`の`test_resume_reports_missing_provenance_path_before_missing_config_data` | SPEC_UNCLEAR |
| A PT2-18 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_unclassified_module_parameter_fails_fast` | 残件 |
| A PT2-19 | 補強または書き直し | `tools/train/zero/tests/test_data.py`の`test_extension_returns_python_scalars_and_little_endian_bytes`、`test_same_normalized_path_is_rejected`、`test_copied_games_are_rejected`ほか4件 | 適用 |
| A PT2-20 | 補強または書き直し | `tools/train/zero/tests/test_data.py`の`test_equivalent_rule_name_is_accepted_and_other_rules_rejected`、`test_article_33_6_equivalent_rule_name_is_accepted_and_other_rules_rejected`、`test_non_mcts_non_selfplay_and_deferred_positions_are_rejected`ほか6件 | 適用 |
| A PT2-21 | 補強または書き直し | `tools/train/zero/tests/test_compare_validation.py`の`test_cpu_cli_with_two_checkpoints_writes_means_matching_diagnostics`、`test_all_files_use_their_header_seed_and_only_trainer_selected_validation_positions` | 適用 |
| A PT2-22 | 補強または書き直し | `tools/train/zero/tests/test_nn_compare.py`の`test_best_move_mismatch_is_reported_without_failing`、`test_nonfinite_inputs_are_rejected_and_only_affected_metrics_are_null` | 適用 |
| A PT2-23 | 補強または書き直し | `tools/train/zero/tests/test_net.py`の`test_trunk_and_heads_follow_the_alphazero_architecture` | 適用 |
| A PT2-24 | 補強または書き直し | `tools/train/zero/tests/test_fixture.py`の`test_init_is_complete_and_records_only_initialization_summary` | 適用 |
| A PT2-25 | 補強または書き直し | `tools/train/zero/tests/test_strict_run.py`の`test_assertion_failure_returns_nonzero`、`test_failure` | 適用 |
| A PT2-26 | 補強または書き直し | `tests/test_accumulation.py` `AccumulationTests.test_every_loss_is_checked_including_the_monitoring_value_result` → `FiniteLossTests.test_every_loss_is_checked_including_the_monitoring_value_result`。 | 適用 |
| A PT2-01／B PT2-01 | 補強または書き直し、削除 | `tools/train/zero/tests/test_training_options.py`の`test_constant_single_pass_all_decay_matches_single_group_sgd_reference` | 書き直しを維持、削除案は見送り |
| A PT2-19／B PT2-02 | 補強または書き直し、削除 | `tools/train/zero/tests/test_data.py`の`test_copied_games_are_rejected`、`test_unselected_games_still_participate_in_duplicate_detection`、`test_duplicate_games_are_rejected_with_or_without_training_positions` | 統合を適用 |
| A PT2-11（整数抽出）／B PT2-03 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_integer_samples_rejects_sample_multiplier_other_than_one`、`tools/train/zero/tests/test_data.py`の`test_integer_sample_count_rejects_a_nonunit_multiplier` | 適用 |
| A PT2-11（引数解析）／B PT2-04 | 補強または書き直し | `tools/train/zero/tests/test_cli.py`の`test_samples_parses_latest_and_positive_integers` | 残件 |
| A PT2-11（バッチ検査）／B PT2-05 | 補強または書き直し | `tools/train/zero/tests/test_fabric.py`の`test_batch_is_divisible_by_microbatch_before_loading`、`test_microbatch_count_is_divisible_by_world_size`、`tools/train/zero/tests/test_train.py`の`test_resume_rejects_indivisible_saved_batch_before_reading_data` | 一部適用 |
| A PT2-12・PT2-13・PT2-14／B PT2-06 | 補強または書き直し | `tests/test_train.py`の上記分析者A3候補にある9件。 | 残件 |
| A PT2-18／B PT2-07 | 補強または書き直し | `tools/train/zero/tests/test_training_options.py`の`test_unclassified_module_parameter_fails_fast` | 残件 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いの一覧である。
両分析者がソースコードと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| PT-G01 | PT1 | 再開時の生成記録に元の生成条件を残すこと。GPU枚数やスレッド数が異なる機械へ移っても、生成済み工程の記録は変更しない。 | `tools/train/zero/minase_zero/runner.py:20-29,96-99` | 層2 | A |
| PT-G02 | PT1 | 同名シードを再利用するときに台帳全体の妥当性を検証すること。不正な別行、既存区間の重複、同名行の不正な日時があれば生成を開始しない。 | `tools/train/zero/minase_zero/rl.py:3-5,36-63`、`docs/plans/archived/alphazero-rl.md:121-123` | 層1 | A |
| PT-G03 | PT1 | 既存の確定済みチャンクが遠隔の内容と異なる場合に停止すること。再接続時にNASと遠隔の両方にある`.mnsd`または確定印が一致しなければ、学習にも完了印の確定にも進まない。 | `tools/train/zero/minase_zero/runner.py:89-92` | 層2 | A |
| PT-G04 | PT1 | 照合の全体終了コードと個別結果が矛盾する場合に拒否すること。`check.exit=0`であっても個別の終了コードが0でない場合、`.compare.json`が1行でない場合、複数行の比較結果が出た場合、または負値や非有限値を含む不正な`elapsed-seconds`が出力された場合に`Runner.checking`が拒否し、ネットを公表しない。 | `tools/train/zero/minase_zero/runner.py:75-76,1205-1221`、`docs/guides/alphazero-network-check.md:84-99`、`tools/train/zero/minase_zero/runner.py:72-73, 102`、`docs/guides/alphazero-network-check.md:119-125`、`runner.py:1194-1208` | 層1 | A、B |
| PT-G05 | PT1 | 診断で推論モードと合法手の最大値を実際に使うこと。最小ラベル以外が最大になる合法手、不合法手のさらに大きい値、学習モードと推論モードで結果が異なる小型ネットを使う。 | `tools/train/zero/minase_zero/external.py:5-7` | 層1 | A |
| PT-G06 | PT1 | 計数と再生の間の教師データ変更および保持件数不一致を拒否すること。計数後に教師データの件数やメタデータが変更された場合や、保持件数や検証件数が選択した件数と一致しない場合に、変更を検出して学習へ進まない。 | `tools/train/zero/minase_zero/data.py:258-269,278-289`、`tools/train/zero/minase_zero/train.py:24-26`、`tools/train/zero/minase_zero/data.py:259-266` | 層1 | A、B |
| PT-G07 | PT1 | 生成済み工程で片方のログが欠落している場合に拒否すること。`summary.json`とチャンクが揃っていても、`.out`または`.err`のいずれかが欠落していれば再利用を拒否する。 | `tools/train/zero/minase_zero/runner.py:92,1049-1051`、`tools/train/zero/minase_zero/runner.py:86`、`runner.py:1058-1060` | 層1 | A、B |
| PT-G08 | PT1 | 遠隔プロセスの状態照会における不正応答の拒否と失敗時の記録。負の終了コード、終了コード256、未知の状態、または状態照会での例外が発生した場合は正常完了とせず、`result=null`を記録する。 | `tools/train/zero/minase_zero/runner.py:108-110,733-743,769-773` | 層1 | A |
| PT-G09 | PT1 | 集計コマンド本体が失敗したときにネットや台帳を公表しないこと。`teacher-stats --help`は成功しても本体が0以外の終了コードで終了する場合や、JSONオブジェクト以外を返す場合に、ネットおよび両台帳（`sessions.jsonl`と`cycles.jsonl`）を確定しない。 | `tools/train/zero/minase_zero/runner.py:1306-1315`、`docs/guides/testing-minase-rules.md:49-55`、`tools/train/zero/minase_zero/runner.py:15`、`runner.py:1291-1297` | 層2、層1（B） | A、B |
| PT-G10 | PT1 | 同一サイクルにおける教師ファイル名の重複および空一覧の拒否。`summary.json`の`training_files`が空配列であるとき、リスト以外の不正な型であるとき、または同一ファイルが重複しているときに、`replay_buffer`がそれぞれ個別に拒否する。 | `tools/train/zero/minase_zero/runner.py:56-63,354-367`、`tools/train/zero/minase_zero/runner.py:55-63`、`runner.py:328-329, 341-342` | 層1 | A、B |
| PT-G11 | PT1 | `last_cycle >= first_cycle`の制約に違反した引数を`Options`が起動前に拒否する。この検査をすり抜けると空ループで正常終了し、借りた機械の導入時間と費用だけを消費する。 | `docs/guides/alphazero-training.md:191`、`tools/train/zero/minase_zero/runner.py:249-250` | 層1 | B |
| PT-G12 | PT1 | 遠隔プロセスの状態照会で、`new`、`running`、および`0`〜`255`の終了コードを表す文字列以外の不正な文字列を`Remote._parse_status`が`ValueError`で拒否する。 | `tools/train/zero/minase_zero/runner.py:119`、`runner.py:725-730` | 層1 | B |
| PT-G13 | PT2 | 再開時に総更新数や消費済み局面数が整合しない保存データを拒否すること。`total_steps != sample_count // batch_size`や`positions_seen != completed_steps * batch_size`となる保存データ、および全体の訓練数または検証数だけを変えた保存データを拒否し、拒否後はファイルを変えない。 | `tools/train/zero/minase_zero/train.py:89-90,770-776`、`tools/train/zero/minase_zero/train.py:30-31,48-50`、`:715-718` |  | A、B |
| PT-G14 | PT2 | 初期最適化器の群とパラメータの不整合。親の`weight_decay_targets`の不正値、指定と群数の不一致、指定なしの複数群、重複ID、形の違う`momentum_buffer`を拒否する。 | `tools/train/zero/minase_zero/train.py:63-70,842-876`、`tools/train/zero/minase_zero/train.py:72-77,841-868` |  | A、B |
| PT-G15 | PT2 | 計数と再生の間の教師データの変更を拒否すること。メタデータの変更、保持した訓練行数の不一致、および検証行数の不一致を個別に拒否する。 | `tools/train/zero/minase_zero/data.py:258-269,272-289`、`tools/train/zero/mnsd_reader/src/lib.rs:14-18`、`tools/train/zero/minase_zero/data.py:263-271,286` |  | A、B |
| PT-G16 | PT2 | 保存失敗時の既存チェックポイントの保全。一時ファイル書き込み中のエラーで直前の確定済みチェックポイントを壊さず、未確定の要約を公表しない。 | `tools/train/zero/minase_zero/train.py:3-7,187-201,211-213` |  | A |
| PT-G17 | PT2 | 検証集合が空の場合に更新を拒否すること。訓練標本がある一方で最新側の検証局面が0件のときは、更新とチェックポイント保存に進まない。 | `tools/train/zero/minase_zero/train.py:116,621-626` |  | A |
| PT-G18 | PT2 | `torchrun`環境の不正値を拒否すること。値が非整数、0以下のworld size、範囲外のrank、および`LOCAL_RANK != RANK`を`training_fabric`が起動前に拒否する。 | `tools/train/zero/minase_zero/train.py:24-29,280-287` |  | A |
| PT-G19 | PT2 | 再開時の時間とRSSの累積規則。保存済み時間への加算とRSSの大きい側の選択を、大小関係を入れ替えた既知値で検査する。 | `tools/train/zero/minase_zero/train.py:119-124,777-779` |  | A |
| PT-G20 | PT2 | 候補を持つのに合法手列が空の拡張出力を`read_file`が拒否する。候補の欠落とは異なる検査である。 | `tools/train/zero/minase_zero/data.py:109-114,175-178` |  | A |
| PT-G21 | PT2 | 固定局面集の不正な構造を拒否すること。`evaluate_fixture`が、空の局面集、整数でないか範囲外の入力面添字、および型または範囲が不正な方策ラベルを拒否する。検査が欠けると負の添字で末尾要素を黙って参照する。 | `tools/train/zero/minase_zero/fixture.py:19-28,36-39`、`tools/train/zero/minase_zero/fixture.py:19-39` |  | A、B |
| PT-G22 | PT2 | 比較用JSONの不正な構造を拒否すること。`read_result`が、必須欄（`network_sha256`）の欠落や非文字列、`sfen`が文字列でない場合、整数の代わりの`bool`値（`value`）、および壊れた着手対（`moves`要素の型・長さ違反）を拒否する。実CLIは不正構造で要約を1行出す現在の代表例を残す。 | `tools/train/zero/nn_compare.py:33-55`、`tools/train/zero/nn_compare.py:42-61`、`test_nn_compare.py:303` |  | A、B |
| PT-G23 | PT2 | 選択局面の合法手欠落の拒否と、診断のマスク外合法手・非有限値の拒否。合法手数0、マスク外`legal_labels`、`diagnose`の非有限値を拒否する。 | `tools/train/zero/minase_zero/data.py:107-108,170-171`、`tools/train/zero/minase_zero/train.py:478,487-488,528-529` |  | B |
| PT-G24 | PT2 | `torchrun`環境変数が整数でない場合、ランクが範囲外の場合、および`LOCAL_RANK != RANK`の場合と、CUDA不在またはbf16非対応GPUを拒否すること。 | `tools/train/zero/minase_zero/train.py:29-30,250-254,267-273`、`test_fabric.py:144`、`test_train.py:179` |  | B |
| PT-G25 | PT2 | `init`と`train`の数値設定（`blocks`、`channels`、`seed`、`cycle`、`checkpoint_steps`、`lr`、`momentum`、`weight_decay`、`clip_grad_norm`、`value_lambda`）が範囲外または非有限である場合の拒否、および`_load_checkpoint`の入力が辞書でない場合やステップ数が不正である場合の拒否。 | `tools/train/zero/minase_zero/train.py:132-135,239-243,267-276,368-380` |  | B |
