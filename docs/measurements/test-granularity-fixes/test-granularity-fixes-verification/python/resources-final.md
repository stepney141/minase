# zeroと同梱のPythonのテストの資源測定

対象はコミット `6fc879561133aad616128ef226afe5749b2b34a8` のGC16〜GC23とZ1〜Z9である。

## テストごとの測り方

`resource-targets.tsv` に、基点で変異の検査などを担当したテストから最終のテストへの対応と、準備しない資源を示す。
1件ずつ `unittest` に完全名を渡し、`nice -n 10` の下で `/usr/bin/time -v` と `strace -f` で別々に実行した。
経過秒と最大常駐メモリは計時側だけから取る。最大常駐メモリの単位はMiBである。
プロセス・スレッドの生成と `O_CREAT` を付けた `openat` の成功数には、フェーズ0の `resources/measure.py` の集計関数を使う。
トレース側では、教師ファイルの読み込みとtorchrunの起動も観測する。学習、初期化、ONNX書き出し、Fabricの起動、ネットの構築はPythonの関数呼び出しから確認する。

```bash
root=$PWD
out=$root/docs/measurements/test-granularity-fixes/test-granularity-fixes-verification/python
mkdir -p "$out/source"
git archive 6fc87956 tools/train/zero docs/measurements/alphazero-inference-transfer \
  docs/measurements/alphazero-multi-gpu scripts/vast/common crates/minase/tests/fixtures |
  tar -xf - -C "$out/source"
git rev-parse 6fc87956 > "$out/source-commit.txt"
cd tools/train/zero
source ./env.sh
export CUDA_VISIBLE_DEVICES= UV_NO_SYNC=1 PYTHONDONTWRITEBYTECODE=1 CARGO_BUILD_JOBS=3
export OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 TORCHINDUCTOR_COMPILE_THREADS=2
nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" -B "$out/run-final-resources.py"
```

`strace` の実行ファイルのパスは、環境変数 `STRACE` で渡した。

## 基点と最終コミットの測定値

フェーズ0の `docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/baseline.tsv` のPythonの行はGC24だけで、zeroと同梱のPythonの本表の候補を含まない。
したがって基点欄の「未収録」は計測値がないことを示す。0回または0秒を表すものではない。
最終コミットでは95件を測り、95件の計時とトレースの両実行が通った。
準備しない資源を定めた70件のすべてで、禁止された操作は0回だった。
操作ごとの値は `resources-final.tsv` に記録した。

| 最終のテスト | 基点のRSS、秒、生成、作成 | 最終の最大RSS（MiB） | 秒 | プロセス生成 | スレッド生成 | 作成 | 結果 |
|---|---|---:|---:|---:|---:|---:|---|
| `test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating` | 未収録 | 26.332 | 0.16 | 2 | 0 | 11 | 成功 |
| `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_records_generator_argv_in_odd_round_order` | 未収録 | 25.133 | 0.45 | 6 | 0 | 64 | 成功 |
| `test_measure_generation.MeasurementTests.test_duplicate_in_later_round_prevents_all_generation` | 未収録 | 25.176 | 0.07 | 0 | 0 | 6 | 成功 |
| `test_measure_generation.MeasurementTests.test_duplicate_run_is_rejected_from_existing_records` | 未収録 | 25.105 | 0.06 | 0 | 0 | 8 | 成功 |
| `test_measure_generation.MeasurementTests.test_incomplete_nonzero_exit_preserves_game_files` | 未収録 | 25.078 | 0.15 | 1 | 0 | 14 | 成功 |
| `test_measure_generation.MeasurementTests.test_missing_summary_preserves_log_and_games_for_nonzero_exit` | 未収録 | 25.246 | 0.08 | 0 | 0 | 8 | 成功 |
| `test_measure_generation.MeasurementTests.test_report_rejects_duplicate_stdout_fields` | 未収録 | 24.898 | 0.07 | 0 | 0 | 7 | 成功 |
| `test_measure_generation.MeasurementTests.test_report_rejects_non_integer_summary_counts` | 未収録 | 25.117 | 0.08 | 0 | 0 | 10 | 成功 |
| `test_measure_generation.MeasurementTests.test_report_requires_a_sha256_checksum` | 未収録 | 25.102 | 0.08 | 0 | 0 | 7 | 成功 |
| `test_measure_generation.MeasurementTests.test_report_requires_strictly_positive_elapsed_seconds` | 未収録 | 25.180 | 0.08 | 0 | 0 | 13 | 成功 |
| `test_measure_generation.MeasurementTests.test_round_parity_uses_absolute_round_numbers` | 未収録 | 25.230 | 0.07 | 0 | 0 | 15 | 成功 |
| `test_measure_generation.MeasurementTests.test_run_records_counts_arguments_environment_and_deletes_only_games` | 未収録 | 25.340 | 0.11 | 2 | 0 | 23 | 成功 |
| `tests.test_accumulation.AccumulationTests.test_gradients_are_the_mean_and_statistics_update_for_every_microbatch` | 未収録 | 811.113 | 12.45 | 7 | 1 | 4 | 成功 |
| `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 未収録 | 686.043 | 1.59 | 0 | 0 | 1 | 成功 |
| `tests.test_batch_assignment.TrainingAssignmentTests.test_momentum_and_loss_averages_include_each_update_across_saves` | 未収録 | 742.777 | 1.79 | 0 | 1 | 14 | 成功 |
| `tests.test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows` | 未収録 | 817.941 | 18.42 | 34 | 58 | 49 | 成功 |
| `tests.test_cli.SamplesArgumentTests.test_resume_rejects_samples` | 未収録 | 685.895 | 1.58 | 0 | 0 | 2 | 成功 |
| `tests.test_cli.SamplesArgumentTests.test_samples_is_required_and_rejects_invalid_values` | 未収録 | 685.844 | 1.50 | 0 | 0 | 2 | 成功 |
| `tests.test_cli.SamplesArgumentTests.test_samples_parses_latest_and_positive_integers` | 未収録 | 685.973 | 1.55 | 0 | 0 | 2 | 成功 |
| `tests.test_compare_validation.ComparisonFileTests.test_cpu_cli_with_two_checkpoints_writes_means_matching_diagnostics` | 未収録 | 716.203 | 4.29 | 1 | 0 | 4 | 成功 |
| `tests.test_compare_validation.ComparisonOutputTests.test_existing_output_is_preserved` | 未収録 | 685.941 | 1.57 | 0 | 0 | 2 | 成功 |
| `tests.test_compile.CompilationSettingsTests.test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward` | 未収録 | 701.867 | 1.74 | 0 | 0 | 1 | 成功 |
| `tests.test_compile.CompileTests.test_checkpoint_uses_original_keys_and_updated_weights_after_multiple_updates` | 未収録 | 819.461 | 6.63 | 8 | 10 | 19 | 成功 |
| `tests.test_compile.CompileTests.test_final_diagnostics_distinguish_latest_from_replay_history` | 未収録 | 818.953 | 6.61 | 8 | 10 | 19 | 成功 |
| `tests.test_compile.CompileTests.test_two_updates_and_all_diagnostics_share_the_compilation_budget` | 未収録 | 819.039 | 6.75 | 8 | 10 | 19 | 成功 |
| `tests.test_compile.GradientToolTests.test_gradient_tool_writes_cpu_results_from_init_and_an_external_directory` | 未収録 | 815.297 | 11.09 | 10 | 4 | 14 | 成功 |
| `tests.test_export.ExportArgumentTests.test_existing_output_is_preserved_without_a_checkpoint` | 未収録 | 685.750 | 1.50 | 0 | 0 | 2 | 成功 |
| `tests.test_export.ExportArgumentTests.test_export_checkpoint_and_output_are_required` | 未収録 | 685.406 | 1.54 | 0 | 0 | 1 | 成功 |
| `tests.test_export.ExportTests.test_export_matches_init_bytes_and_reports_written_checksum` | 未収録 | 717.137 | 4.91 | 2 | 0 | 11 | 成功 |
| `tests.test_external.ExternalArgumentTests.test_existing_output_and_dangling_symlink_are_rejected_immediately` | 未収録 | 685.770 | 1.46 | 0 | 0 | 2 | 成功 |
| `tests.test_external.ExternalArgumentTests.test_external_eval_accepts_only_cpu_and_cuda_device_names` | 未収録 | 685.656 | 1.51 | 0 | 0 | 1 | 成功 |
| `tests.test_external.ExternalArgumentTests.test_external_eval_reports_cuda_unavailable_after_parsing` | 未収録 | 686.391 | 1.47 | 0 | 0 | 2 | 成功 |
| `tests.test_external.ExternalArgumentTests.test_external_eval_requires_its_arguments` | 未収録 | 685.707 | 1.49 | 0 | 0 | 1 | 成功 |
| `tests.test_external.ExternalEvaluationTests.test_cli_records_provenance_and_does_not_modify_checkpoint` | 未収録 | 706.625 | 3.05 | 1 | 0 | 5 | 成功 |
| `tests.test_fabric.FabricArgumentTests.test_batch_is_divisible_by_microbatch_before_loading` | 未収録 | 685.480 | 1.44 | 0 | 0 | 2 | 成功 |
| `tests.test_fabric.FabricArgumentTests.test_microbatch_count_is_divisible_by_world_size` | 未収録 | 685.789 | 1.49 | 0 | 0 | 2 | 成功 |
| `tests.test_fabric.FabricArgumentTests.test_new_and_resumed_training_require_replay_threads` | 未収録 | 685.746 | 1.52 | 0 | 0 | 2 | 成功 |
| `tests.test_fabric.FabricArgumentTests.test_new_training_requires_microbatch_size` | 未収録 | 685.777 | 1.50 | 0 | 0 | 2 | 成功 |
| `tests.test_fabric.FabricArgumentTests.test_train_outside_torchrun_and_missing_environment_variables_fail` | 未収録 | 685.672 | 3.02 | 1 | 0 | 2 | 成功 |
| `tests.test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers` | 未収録 | 686.859 | 4.38 | 3 | 9 | 2 | 成功 |
| `tests.test_fabric.FabricTests.test_both_ranks_clip_the_synchronized_gradient_to_the_same_limit` | 未収録 | 816.438 | 10.15 | 17 | 29 | 22 | 成功 |
| `tests.test_fabric.FabricTests.test_only_rank_zero_computes_provenance` | 未収録 | 787.820 | 7.48 | 17 | 29 | 20 | 成功 |
| `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` | 未収録 | 786.402 | 12.88 | 26 | 45 | 18 | 成功 |
| `tests.test_fabric.FabricTests.test_process_group_cleanup_on_success_and_exception_in_torchrun` | 未収録 | 690.004 | 4.37 | 2 | 13 | 3 | 成功 |
| `tests.test_fabric.FabricTests.test_two_rank_cli_rejects_indivisible_microbatch_count_before_loading` | 未収録 | 681.758 | 4.39 | 3 | 9 | 3 | 成功 |
| `tests.test_fixture.FixtureTests.test_other_weights_are_rejected_before_output` | 未収録 | 718.816 | 4.02 | 2 | 0 | 13 | 成功 |
| `tests.test_lr_schedule.LearningRateBoundaryTests.test_learning_rate_before_at_and_after_warmup` | 未収録 | 685.867 | 1.49 | 0 | 0 | 1 | 成功 |
| `tests.test_lr_schedule.LearningRateBoundaryTests.test_resume_requires_an_explicit_base_learning_rate` | 未収録 | 671.547 | 1.49 | 0 | 0 | 1 | 成功 |
| `tests.test_lr_schedule.LearningRateUpdateTests.test_each_optimizer_group_has_scheduled_lr_at_step` | 未収録 | 790.754 | 3.79 | 7 | 10 | 16 | 成功 |
| `tests.test_lr_schedule.LearningRateUpdateTests.test_next_cycle_uses_saved_optimizer_step_at_warmup_boundary` | 未収録 | 792.617 | 3.68 | 7 | 10 | 16 | 成功 |
| `tests.test_replay_buffer.ReplayBufferArgumentTests.test_new_training_requires_latest_data` | 未収録 | 685.961 | 1.57 | 0 | 0 | 2 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_integer_samples_selects_requested_count_without_replacement_and_drops_tail` | 未収録 | 688.371 | 1.47 | 0 | 4 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_latest_paths_must_match_the_suffix_as_strings_in_order` | 未収録 | 673.699 | 1.56 | 0 | 1 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_latest_size_equal_to_batch_size_makes_one_full_update` | 未収録 | 674.832 | 1.53 | 0 | 2 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail` | 未収録 | 688.168 | 1.57 | 0 | 28 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_same_seed_reproduces_selection_and_other_seed_changes_it` | 未収録 | 688.195 | 1.58 | 0 | 3 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_sample_count_includes_exact_replay_size` | 未収録 | 681.707 | 1.55 | 0 | 1 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_samples_outside_training_bounds_fail_before_replay` | 未収録 | 686.250 | 1.52 | 0 | 6 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTests.test_selected_positions_exclude_validation_and_keep_only_latest_validation` | 未収録 | 688.418 | 1.52 | 0 | 1 | 4 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTrainTests.test_resume_can_change_world_size_and_replay_threads` | 未収録 | 790.805 | 11.03 | 26 | 47 | 33 | 成功 |
| `tests.test_replay_buffer.ReplayBufferTrainTests.test_sigkill_resume_matches_uninterrupted_training` | 未収録 | 796.688 | 30.44 | 78 | 135 | 107 | 成功 |
| `tests.test_replay_buffer.SamplingTests.test_sampling_rejects_count_above_total` | 未収録 | 685.828 | 1.44 | 0 | 0 | 1 | 成功 |
| `tests.test_replay_buffer.SamplingTests.test_sparse_sampling_matches_the_exchange_contract_and_preserves_random_state` | 未収録 | 686.895 | 1.48 | 0 | 0 | 1 | 成功 |
| `tests.test_runner.CycleTests.test_two_cycles_record_provenance_checks_cost_and_immutable_networks` | 未収録 | 686.855 | 3.28 | 58 | 0 | 273 | 成功 |
| `tests.test_train.DataListTests.test_invalid_data_lists_report_filename_and_one_error_line` | 未収録 | 686.012 | 1.47 | 0 | 0 | 8 | 成功 |
| `tests.test_train.ResumeTests.test_final_checkpoint_recreates_outputs_without_updates` | 未収録 | 745.223 | 1.75 | 0 | 1 | 13 | 成功 |
| `tests.test_train.ResumeTests.test_legacy_checkpoint_without_samples_cannot_resume` | 未収録 | 690.027 | 1.47 | 0 | 0 | 2 | 成功 |
| `tests.test_train.ResumeTests.test_resume_checks_both_saved_sampling_records` | 未収録 | 686.230 | 1.46 | 0 | 0 | 1 | 成功 |
| `tests.test_train.ResumeTests.test_resume_checks_each_file_size_and_position_counts` | 未収録 | 686.117 | 1.44 | 0 | 0 | 1 | 成功 |
| `tests.test_train.ResumeTests.test_resume_compares_original_path_strings` | 未収録 | 686.047 | 1.46 | 0 | 0 | 1 | 成功 |
| `tests.test_train.ResumeTests.test_resume_keeps_the_recorded_content_hash` | 未収録 | 741.914 | 1.71 | 0 | 1 | 11 | 成功 |
| `tests.test_train.ResumeTests.test_resume_reads_a_single_replay_file_from_the_checkpoint` | 未収録 | 741.344 | 1.71 | 0 | 1 | 9 | 成功 |
| `tests.test_train.ResumeTests.test_resume_reads_saved_paths_without_the_original_data_list` | 未収録 | 741.488 | 1.71 | 0 | 1 | 10 | 成功 |
| `tests.test_train.ResumeTests.test_resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint` | 未収録 | 692.391 | 1.49 | 0 | 1 | 6 | 成功 |
| `tests.test_train.ResumeTests.test_resume_rejects_changed_base_learning_rate_before_loading` | 未収録 | 690.180 | 1.47 | 0 | 0 | 2 | 成功 |
| `tests.test_train.ResumeTests.test_resume_rejects_mismatched_file_metadata_without_writing` | 未収録 | 692.254 | 1.47 | 0 | 1 | 9 | 成功 |
| `tests.test_train.ResumeTests.test_resume_reports_missing_provenance_path_before_missing_config_data` | 未収録 | 690.473 | 1.50 | 0 | 0 | 3 | 成功 |
| `tests.test_train.TrainValidationTests.test_cpu_bf16_is_rejected` | 未収録 | 686.238 | 1.48 | 0 | 0 | 2 | 成功 |
| `tests.test_train.TrainValidationTests.test_empty_training_diagnostic_sample_is_rejected_before_updates` | 未収録 | 691.809 | 1.49 | 0 | 2 | 6 | 成功 |
| `tests.test_train.TrainValidationTests.test_invalid_commit_is_rejected_before_output` | 未収録 | 685.938 | 1.41 | 0 | 0 | 1 | 成功 |
| `tests.test_train.TrainValidationTests.test_missing_checkpoint_does_not_create_output` | 未収録 | 686.008 | 1.47 | 0 | 0 | 2 | 成功 |
| `tests.test_train.TrainValidationTests.test_nonempty_training_output_is_preserved` | 未収録 | 689.352 | 1.49 | 0 | 0 | 4 | 成功 |
| `tests.test_train.TrainValidationTests.test_summary_marks_a_finished_run` | 未収録 | 686.168 | 1.47 | 0 | 0 | 3 | 成功 |
| `tests.test_train.TrainValidationTests.test_training_cli_reports_one_error_line_and_exits_one` | 未収録 | 686.027 | 3.00 | 1 | 0 | 1 | 成功 |
| `tests.test_train.TrainValidationTests.test_unfinished_training_cannot_initialize_the_next_cycle` | 未収録 | 690.133 | 1.49 | 0 | 0 | 3 | 成功 |
| `tests.test_train.TrainingCycleTests.test_init_carries_momentum_and_optimizer_steps_with_new_settings` | 未収録 | 799.316 | 3.53 | 7 | 3 | 14 | 成功 |
| `tests.test_train.TrainingCycleTests.test_legacy_finished_checkpoint_can_initialize_the_next_cycle` | 未収録 | 794.180 | 3.60 | 7 | 10 | 14 | 成功 |
| `tests.test_train.TrainingCycleTests.test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen` | 未収録 | 793.785 | 3.55 | 7 | 10 | 14 | 成功 |
| `tests.test_train.TrainingCycleTests.test_summary_contains_three_final_diagnostics_and_loading_rss` | 未収録 | 795.758 | 3.60 | 7 | 10 | 19 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_counts_exclude_the_tail_and_old_validation` | 未収録 | 688.234 | 1.49 | 0 | 1 | 3 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_cpu_environment_records_the_actual_versions_and_machine` | 未収録 | 686.062 | 1.47 | 0 | 0 | 1 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_data_order_digest_preserves_each_global_batch_in_order` | 未収録 | 686.012 | 1.42 | 0 | 0 | 1 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_file_provenance_preserves_argument_path_and_source_metadata` | 未収録 | 688.246 | 1.48 | 0 | 1 | 3 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_final_diagnostic_sets_use_the_selected_game_occurrences` | 未収録 | 688.434 | 1.46 | 0 | 1 | 3 | 成功 |
| `tests.test_train.TrainingRecordsTests.test_sampling_digest_preserves_seed_and_selection_order` | 未収録 | 688.008 | 1.46 | 0 | 1 | 3 | 成功 |

## zeroのスイート全体の時間

基点はコミット `21222794` である。基点と最終は同じ計時関数を使い、`setUpClass` の呼び出しとテストメソッド本文を単調な時計で直接測った。
スイート全体はモジュールの検出、個別の準備と後始末も含めて別に計時した。時間は合否に使わない。
最終の計時は353件で成功し、対象環境にCUDAとPythonのONNX Runtimeがなかったため2件をスキップした。

| 区間 | 基点（秒） | 最終（秒） |
|---|---:|---:|
| クラスの共通準備の合計 | 130.446 | 10.486 |
| テスト本文の合計 | 373.037 | 145.313 |
| スイート全体 | 508.356 | 157.814 |

同じ環境で全体の計時とふるまいの採取を次のように実行した。

```bash
p=$out
cd "$out/source/tools/train/zero"
nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" "$p/measure_durations.py" "$out/durations-final.tsv"
nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" "$p/capture_behavior.py" "$out/behavior-final.json"
```

## 同じ設定のCPU学習の出力

初期化シード29と抽出シード42、同じ3ファイル、同じランク数で4更新を行った。
1ランクと2ランクのそれぞれで、`model.onnx` のSHA-256と学習曲線が `behavior-base.json` と `behavior-final.json` で一致した。
ここで比較しているのは同じランク数の基点と最終コミットであり、異なるランク数同士ではない。
