# Rust学習器のテストが使う資源

基点 `e473d33598004e6c7a6b712c8da182543a5bf01c` と変更後 `6fc87956` を比べる。
基点の対象は `docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/baseline.tsv` の `trainer` 欄である。
変更後は同じ判断や代表例を担当するテストと、準備しない資源を完了条件に持つテストを測った。
一つのテストを複数に分けた場合と、複数のテストを一つに集めた場合の対応は [resource-targets.tsv](resource-targets.tsv) にある。
`baseline_target` と `baseline_test` が基点のターゲットとテスト名を、`target` と `test` が変更後のものを表す。

## 測定方法

通常のテストプロファイルと既定のフィーチャで `minase-trainer` の対象バイナリをビルドした。
`XDG_CACHE_HOME` と `RUSTUP_TOOLCHAIN` は設定せず、`CARGO_BUILD_JOBS=3` と `nice -n 10` を使った。
測定機のCPUは Intel Core Ultra 7 265KF（物理20コア、論理20コア）で、Rustは1.100.0、GNU timeは1.10、straceは7.3だった。
フェーズ0の `resources/measure.py` が、各テストを完全名と `--exact --test-threads=1` でそれぞれ2回起動する。
1回目は `/usr/bin/time -v` の最大常駐メモリ（KiBを1,024で割ったMiB）と経過秒を記録する。
2回目は `strace -f` で、成功した子プロセス生成、スレッド生成、および `O_CREAT` 付きの `openat` を数える。
テストの最初のプロセスは子プロセス数に入らない。ファイル作成操作には既存ファイルを開き直した成功も含まれる。
経過秒は作業機の負荷で変わるため、合否に使わない。

```bash
unset XDG_CACHE_HOME RUSTUP_TOOLCHAIN
export CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR=target
nice -n 10 cargo test --locked --offline -p minase-trainer --lib --bin minase-trainer \
  --test calibration --test diagnostics --test fm_train --test joint_train \
  --test nn --test pst_train --test spill --test train_cli --no-run --message-format=json
```

測定用の対象表には [resource-targets.tsv](resource-targets.tsv) の先頭6列を使い、全列が同じ行を重複させない。
ビルドのJSONから `profile.test=true` の `executable` を取り出し、ターゲットごとに `--binary minase-trainer/<ターゲット>/default=<パス>` を指定する。
リポジトリの根で測定する。下の `out` と `strace_path` は、それぞれ測定用の出力先と `strace` のパスであり、`"$@"` にターゲットごとの `--binary` を渡す。

```bash
cut -f1-6 "$out/resource-targets.tsv" | awk '!seen[$0]++' > "$out/measure-targets.tsv"
python3 -B docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/resources/measure.py \
  --source-root . --strace "$strace_path" --targets "$out/measure-targets.tsv" \
  --output "$out/resources-final.tsv" "$@"
```

変更後の全測定値は [resources-final.tsv](resources-final.tsv) にある。

## 完了条件が指定する資源

- GC01：`spill_store_checks_bucket_count_without_starting_epoch` はbucketファイルを作らなかった。作成操作9回の内訳は、教師ファイル1回と、2件の受理例で使う `lock`、`train-0.bin`、`validation-0.bin`、`scale-0.bin` 各2回だった。上限の引数検査は作成操作が0回だった。
- GC02：`array_schema_rejects_missing_extra_type_and_shape` は数要素のNPZを読み、モデルを作らない。Simple固有の形式検査の幅は2、LayerStackのヘッダ拒否には重みの配列がない。固定幅のLayerStackの復元は別のテストである。
- GC29：`tests::layerstack_commands_parse_required_teacher_scale_in_process` の子プロセス生成は0回だった。終了コードを検査する代表例は別のテストである。

## 候補別の集計

各欄はテスト数、最大常駐メモリの和（MiB）、経過秒の和、子プロセス数、スレッド数、ファイル作成操作数の順である。
同じ候補内では同じテストを一度だけ数える。全体でもターゲットとテスト名が同じものを一度だけ数える。
各テストの最大常駐メモリの和は、同時に使ったメモリの量ではない。

| 候補 | 基点 | 変更後 |
|---|---:|---:|
| GC01 | 3件 / 36.051 / 0.08 / 0 / 19 / 4749 | 6件 / 36.785 / 0.01 / 0 / 18 / 646 |
| GC02 | 3件 / 1738.851 / 14.59 / 0 / 3 / 1 | 9件 / 173.781 / 0.97 / 0 / 9 / 16 |
| GC03 | 2件 / 412.035 / 0.65 / 0 / 2 / 0 | 5件 / 46.039 / 0.04 / 0 / 5 / 0 |
| GC04 | 1件 / 98.551 / 2.43 / 0 / 1 / 0 | 4件 / 132.257 / 1.01 / 0 / 4 / 7 |
| GC05 | 4件 / 857.715 / 16.90 / 1 / 43 / 57 | 8件 / 474.258 / 7.22 / 0 / 51 / 69 |
| GC06 | 4件 / 481.422 / 5.25 / 0 / 8 / 16 | 4件 / 127.179 / 1.31 / 0 / 8 / 15 |
| GC07 | 1件 / 69.469 / 0.90 / 0 / 7 / 2 | 4件 / 135.825 / 0.78 / 0 / 7 / 4 |
| GC08 | 5件 / 169.382 / 3.67 / 0 / 41 / 62 | 9件 / 219.769 / 4.13 / 0 / 34 / 48 |
| GC09 | 3件 / 95.258 / 2.12 / 0 / 171 / 87 | 5件 / 97.739 / 2.80 / 0 / 174 / 89 |
| GC11 | 7件 / 325.285 / 4.56 / 0 / 106 / 137 | 14件 / 182.851 / 4.63 / 0 / 361 / 239 |
| GC12 | 3件 / 20.914 / 0.21 / 0 / 46 / 69 | 6件 / 42.988 / 0.00 / 0 / 14 / 14 |
| GC13 | 1件 / 53.664 / 1.21 / 0 / 9 / 14 | 3件 / 66.523 / 0.62 / 0 / 13 / 18 |
| GC28 | 2件 / 50.800 / 0.69 / 0 / 13 / 22 | 5件 / 62.633 / 0.43 / 0 / 11 / 15 |
| GC29 | 2件 / 10.875 / 0.00 / 4 / 2 / 0 | 3件 / 15.762 / 0.00 / 1 / 3 / 0 |
| 全体 | 39件 / 4055.948 / 49.00 / 5 / 457 / 5197 | 81件 / 1564.804 / 17.30 / 1 / 524 / 1071 |

変更後の対応表には81件があり、候補をまたぐ重複を含めた85行すべてで計時とトレースに成功した。
候補によってテストの分割や代表例の割り当てが異なるので、件数が違う欄を1件同士の比較とみなさない。
たとえばGC11の変更後の欄には、既存の連続実行と再開の比較を含む。設定の値だけを比較する検査とその実経路の費用は、下表で区別する。

## テストの対応と測定値

値は最大常駐メモリ（MiB）、経過秒、子プロセス数、スレッド数、ファイル作成操作数の順である。
対象の分割や統合を示すため同じ測定値を複数の行に載せている。測定の総数は上の集計を参照。

| 候補 | 基点のテスト | 基点の値 | 変更後のテスト | 変更後の値 |
|---|---|---:|---|---:|
| GC01 | `lib`：`data::spill::tests::epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries` | 9.391 / 0.02 / 0 / 7 / 619 | `lib`：`data::spill::tests::epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries` | 9.375 / 0.01 / 0 / 7 / 619 |
| GC01 | `test:spill`：`bucket_assigner_draws_each_bucket_uniformly` | 4.258 / 0.00 / 0 / 1 / 0 | `test:spill`：`bucket_assigner_draws_each_bucket_uniformly` | 4.000 / 0.00 / 0 / 1 / 0 |
| GC01 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 22.402 / 0.06 / 0 / 11 / 4130 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 6.508 / 0.00 / 0 / 5 / 18 |
| GC01 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 22.402 / 0.06 / 0 / 11 / 4130 | `test:spill`：`spill_store_checks_bucket_count_without_starting_epoch` | 6.258 / 0.00 / 0 / 3 / 9 |
| GC01 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 22.402 / 0.06 / 0 / 11 / 4130 | `test:spill`：`bucket_assigner_preserves_high_bucket_numbers` | 4.156 / 0.00 / 0 / 1 / 0 |
| GC01 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 22.402 / 0.06 / 0 / 11 / 4130 | `lib`：`nnue::train::args::tests::bucket_arguments_check_memory_and_spill_boundaries` | 6.488 / 0.00 / 0 / 1 / 0 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` | 133.406 / 2.80 / 0 / 1 / 0 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 5.598 / 0.00 / 0 / 1 / 4 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` | 133.406 / 2.80 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_wrong_architecture_features_width_and_scale` | 6.094 / 0.00 / 0 / 1 / 5 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` | 133.406 / 2.80 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_wrong_layerstack_weight_name_and_dimensions` | 6.570 / 0.00 / 0 / 1 / 2 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` | 133.406 / 2.80 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::checkpoint_settings_reject_layerstack_trajectory_changes` | 4.691 / 0.00 / 0 / 1 / 0 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings` | 133.406 / 2.80 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::layerstack_optimizer_rejects_negative_variance_and_nonzero_padding` | 4.648 / 0.00 / 0 / 1 / 0 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_resume_preserves_next_update_bits` | 96.164 / 0.55 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::checkpoint_reads_own_keys_and_resumes_with_same_next_update` | 66.875 / 0.60 / 0 / 1 / 2 |
| GC02 | `lib`：`nnue::layerstack::tests::checkpoint_resume_preserves_next_update_bits` | 96.164 / 0.55 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::checkpoint_settings_reject_layerstack_trajectory_changes` | 4.691 / 0.00 / 0 / 1 / 0 |
| GC02 | `lib`：`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` | 1509.281 / 11.24 / 0 / 1 / 1 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 5.598 / 0.00 / 0 / 1 / 4 |
| GC02 | `lib`：`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` | 1509.281 / 11.24 / 0 / 1 / 1 | `lib`：`nnue::simple::tests::checkpoint_round_trip_preserves_next_update_bits` | 67.844 / 0.37 / 0 / 1 / 1 |
| GC02 | `lib`：`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` | 1509.281 / 11.24 / 0 / 1 / 1 | `lib`：`nnue::simple::tests::checkpoint_settings_reject_each_trajectory_change` | 4.594 / 0.00 / 0 / 1 / 0 |
| GC02 | `lib`：`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays` | 1509.281 / 11.24 / 0 / 1 / 1 | `lib`：`nnue::simple::tests::checkpoint_rejects_wrong_simple_weight_name_and_dimensions` | 6.867 / 0.00 / 0 / 1 / 2 |
| GC03 | `lib`：`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates` | 49.379 / 0.14 / 0 / 1 / 0 | `lib`：`nnue::simple::optimizer::tests::adam_coefficients_reject_unrepresentable_effective_rates` | 4.516 / 0.00 / 0 / 1 / 0 |
| GC03 | `lib`：`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates` | 49.379 / 0.14 / 0 / 1 / 0 | `lib`：`nnue::simple::tests::adam_update_preserves_state_on_step_overflow` | 4.973 / 0.00 / 0 / 1 / 0 |
| GC03 | `lib`：`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates` | 49.379 / 0.14 / 0 / 1 / 0 | `lib`：`nnue::simple::tests::adam_update_preserves_weights_moments_and_step_on_late_overflow` | 4.949 / 0.01 / 0 / 1 / 0 |
| GC03 | `lib`：`nnue::simple::tests::adam_two_steps_groups_and_clipping` | 362.656 / 0.51 / 0 / 1 / 0 | `lib`：`nnue::simple::tests::adam_update_assigns_groups_and_clamps_required_arrays` | 27.039 / 0.03 / 0 / 1 / 0 |
| GC03 | `lib`：`nnue::simple::tests::adam_two_steps_groups_and_clipping` | 362.656 / 0.51 / 0 / 1 / 0 | `lib`：`nnue::simple::optimizer::tests::adam_scalar_updates_both_moments_and_bias_correction` | 4.562 / 0.00 / 0 / 1 / 0 |
| GC04 | `lib`：`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members` | 98.551 / 2.43 / 0 / 1 / 0 | `lib`：`nnue::simple::optimizer::tests::real_rows_require_marks_for_signed_zero_moments_and_outliers` | 5.418 / 0.00 / 0 / 1 / 0 |
| GC04 | `lib`：`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members` | 98.551 / 2.43 / 0 / 1 / 0 | `lib`：`nn::checkpoint::tests::mask_rejects_non_boolean_bytes_and_wrong_shape` | 5.879 / 0.00 / 0 / 1 / 3 |
| GC04 | `lib`：`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members` | 98.551 / 2.43 / 0 / 1 / 0 | `lib`：`nnue::simple::tests::checkpoint_round_trips_marks_including_history_only_rows` | 45.648 / 0.29 / 0 / 1 / 1 |
| GC04 | `lib`：`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members` | 98.551 / 2.43 / 0 / 1 / 0 | `lib`：`nnue::simple::tests::checkpoint_restores_missing_marks_but_rejects_malformed_marks` | 75.312 / 0.72 / 0 / 1 / 3 |
| GC05 | `lib`：`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget` | 407.391 / 10.78 / 0 / 14 / 18 | `lib`：`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget` | 77.996 / 1.34 / 0 / 10 / 15 |
| GC05 | `lib`：`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget` | 407.391 / 10.78 / 0 / 14 / 18 | `lib`：`nnue::train::tests::completed_superbatch_is_recoverable_before_finish` | 104.562 / 0.74 / 0 / 6 / 6 |
| GC05 | `test:diagnostics`：`simple_removal_includes_prince_and_records_last_royal_removal` | 302.426 / 2.62 / 0 / 2 / 4 | `test:diagnostics`：`simple_removal_includes_prince_and_records_last_royal_removal` | 51.621 / 0.41 / 0 / 2 / 4 |
| GC05 | `test:train_cli`：`cpu_records_initial_validation_planned_updates_and_tatara_export` | 86.000 / 1.86 / 1 / 15 / 20 | `test:train_cli`：`cpu_records_initial_validation_planned_updates_and_tatara_export` | 51.227 / 0.99 / 0 / 9 / 11 |
| GC05 | `test:train_cli`：`cpu_records_initial_validation_planned_updates_and_tatara_export` | 86.000 / 1.86 / 1 / 15 / 20 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 101.445 / 2.13 / 0 / 10 / 19 |
| GC05 | `test:train_cli`：`cpu_records_initial_validation_planned_updates_and_tatara_export` | 86.000 / 1.86 / 1 / 15 / 20 | `lib`：`diagnostics::nnue_removal::tests::integer_removals_compare_deltas_in_the_original_perspective` | 13.020 / 0.01 / 0 / 1 / 0 |
| GC05 | `test:train_cli`：`cpu_records_initial_validation_planned_updates_and_tatara_export` | 86.000 / 1.86 / 1 / 15 / 20 | `lib`：`diagnostics::nnue_removal::tests::integer_removals_count_terminal_prince_removal_without_evaluating` | 12.973 / 0.02 / 0 / 1 / 0 |
| GC05 | `test:train_cli`：`validation_exports_best_weights_even_when_training_moves_farther` | 61.898 / 1.64 / 0 / 12 / 15 | `test:train_cli`：`validation_exports_best_weights_even_when_training_moves_farther` | 61.414 / 1.58 / 0 / 12 / 14 |
| GC06 | `lib`：`diagnostics::nnue_moves::tests::terminal_moves_never_reach_the_static_evaluator` | 5.609 / 0.00 / 0 / 1 / 0 | `lib`：`diagnostics::nnue_moves::tests::terminal_moves_never_reach_the_static_evaluator` | 5.738 / 0.00 / 0 / 1 / 0 |
| GC06 | `test:diagnostics`：`removal_rejects_scale_mismatch_and_empty_removals_without_report` | 50.680 / 0.85 / 0 / 4 / 7 | `test:diagnostics`：`removal_rejects_scale_mismatch_and_empty_removals_without_report` | 50.535 / 0.87 / 0 / 4 / 7 |
| GC06 | `test:diagnostics`：`simple_moves_record_capture_of_last_king_without_static_evaluation` | 122.707 / 1.78 / 0 / 1 / 5 | `test:diagnostics`：`simple_moves_record_capture_of_last_king_without_static_evaluation` | 19.285 / 0.03 / 0 / 1 / 4 |
| GC06 | `test:diagnostics`：`simple_removal_includes_prince_and_records_last_royal_removal` | 302.426 / 2.62 / 0 / 2 / 4 | `test:diagnostics`：`simple_removal_includes_prince_and_records_last_royal_removal` | 51.621 / 0.41 / 0 / 2 / 4 |
| GC07 | `lib`：`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions` | 69.469 / 0.90 / 0 / 7 / 2 | `lib`：`nnue::simple::bench::tests::bench_settings_reject_different_teacher_scales_for_same_divisor` | 4.555 / 0.00 / 0 / 1 / 0 |
| GC07 | `lib`：`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions` | 69.469 / 0.90 / 0 / 7 / 2 | `lib`：`nnue::simple::bench::tests::skip_fractions_distinguish_previous_present_and_cumulative_marks` | 16.762 / 0.00 / 0 / 1 / 0 |
| GC07 | `lib`：`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions` | 69.469 / 0.90 / 0 / 7 / 2 | `lib`：`nnue::simple::tests::cpu_bench_rejects_checkpoint_for_another_width` | 45.973 / 0.34 / 0 / 2 / 2 |
| GC07 | `lib`：`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions` | 69.469 / 0.90 / 0 / 7 / 2 | `lib`：`nnue::simple::tests::cpu_bench_first_update_uses_restored_moments` | 68.535 / 0.44 / 0 / 3 / 2 |
| GC08 | `test:fm_train`：`equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion` | 27.008 / 0.26 / 0 / 8 / 15 | `lib`：`fm::train::tests::patience_takes_precedence_over_epoch_budget` | 4.965 / 0.00 / 0 / 1 / 0 |
| GC08 | `test:fm_train`：`equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion` | 27.008 / 0.26 / 0 / 8 / 15 | `test:fm_train`：`zero_correction_is_exported_but_excluded` | 26.473 / 0.41 / 0 / 6 / 13 |
| GC08 | `test:nn`：`epoch_zero_ties_strict_improvements_and_patience_boundaries` | 3.621 / 0.00 / 0 / 1 / 0 | `test:nn`：`epoch_zero_ties_strict_improvements_and_patience_boundaries` | 3.574 / 0.00 / 0 / 1 / 0 |
| GC08 | `test:pst_train`：`epoch_zero_is_not_a_candidate_and_equal_losses_stop_at_patience` | 8.148 / 0.03 / 0 / 7 / 14 | `lib`：`pst::train::tests::patience_takes_precedence_over_epoch_budget` | 5.039 / 0.00 / 0 / 1 / 0 |
| GC08 | `test:train_cli`：`validation_exports_best_weights_even_when_training_moves_farther` | 61.898 / 1.64 / 0 / 12 / 15 | `test:train_cli`：`validation_exports_best_weights_even_when_training_moves_farther` | 61.414 / 1.58 / 0 / 12 / 14 |
| GC08 | `test:train_cli`：`validation_plateau_keeps_first_trained_checkpoint_across_resume` | 68.707 / 1.74 / 0 / 13 / 18 | `lib`：`nnue::train::record::tests::validation_history_excludes_initial_and_keeps_first_tie` | 4.578 / 0.00 / 0 / 1 / 0 |
| GC08 | `test:train_cli`：`validation_plateau_keeps_first_trained_checkpoint_across_resume` | 68.707 / 1.74 / 0 / 13 / 18 | `lib`：`nnue::train::record::tests::resume_reconciles_validation_history_at_committed_checkpoint` | 5.613 / 0.01 / 0 / 1 / 2 |
| GC08 | `test:train_cli`：`validation_plateau_keeps_first_trained_checkpoint_across_resume` | 68.707 / 1.74 / 0 / 13 / 18 | `lib`：`nnue::train::tests::validation_patience_stops_at_the_configured_count` | 6.668 / 0.00 / 0 / 1 / 0 |
| GC08 | `test:train_cli`：`validation_plateau_keeps_first_trained_checkpoint_across_resume` | 68.707 / 1.74 / 0 / 13 / 18 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 101.445 / 2.13 / 0 / 10 / 19 |
| GC09 | `test:fm_train`：`continuous_and_resumed_training_match_weights_moments_losses_and_exports` | 40.309 / 1.91 / 0 / 163 / 70 | `test:fm_train`：`continuous_and_resumed_training_match_weights_moments_losses_and_exports` | 35.105 / 2.53 / 0 / 164 / 72 |
| GC09 | `test:fm_train`：`five_zero_embedding_gradients_fail_and_preserve_their_record` | 18.594 / 0.08 / 0 / 4 / 6 | `test:fm_train`：`five_zero_embedding_gradients_fail_and_preserve_their_record` | 18.309 / 0.11 / 0 / 4 / 6 |
| GC09 | `test:fm_train`：`five_zero_embedding_gradients_fail_and_preserve_their_record` | 18.594 / 0.08 / 0 / 4 / 6 | `lib`：`fm::train::tests::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 4.551 / 0.00 / 0 / 1 / 0 |
| GC09 | `test:joint_train`：`five_zero_coefficient_gradients_fail_with_norms_preserved` | 36.355 / 0.13 / 0 / 4 / 11 | `test:joint_train`：`five_zero_coefficient_gradients_fail_with_norms_and_no_export` | 35.379 / 0.16 / 0 / 4 / 11 |
| GC09 | `test:joint_train`：`five_zero_coefficient_gradients_fail_with_norms_preserved` | 36.355 / 0.13 / 0 / 4 / 11 | `lib`：`joint::train::tests::first_five_coefficient_gradients_distinguish_zero_and_nonzero` | 4.395 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:calibration`：`resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing` | 7.480 / 0.16 / 0 / 18 / 42 | `lib`：`pst::record::tests::resume_rejects_changes_to_calibration_path_or_document` | 7.637 / 0.00 / 0 / 2 / 5 |
| GC11 | `test:calibration`：`resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing` | 7.480 / 0.16 / 0 / 18 / 42 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:fm_train`：`resume_rejects_trajectory_changes_and_input_changes_before_writing` | 54.164 / 0.97 / 0 / 20 / 18 | `lib`：`fm::record::tests::fm_resume_configuration_keeps_all_trajectory_fields` | 7.512 / 0.00 / 0 / 2 / 3 |
| GC11 | `test:fm_train`：`resume_rejects_trajectory_changes_and_input_changes_before_writing` | 54.164 / 0.97 / 0 / 20 / 18 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:fm_train`：`resume_rejects_trajectory_changes_and_input_changes_before_writing` | 54.164 / 0.97 / 0 / 20 / 18 | `test:fm_train`：`fm_resume_rejection_preserves_all_artifact_bytes` | 8.848 / 0.00 / 0 / 2 / 9 |
| GC11 | `test:fm_train`：`resume_rejects_trajectory_changes_and_input_changes_before_writing` | 54.164 / 0.97 / 0 / 20 / 18 | `test:fm_train`：`continuous_and_resumed_training_match_weights_moments_losses_and_exports` | 35.105 / 2.53 / 0 / 164 / 72 |
| GC11 | `test:joint_train`：`resume_rejects_trajectory_changes_before_writing` | 55.262 / 1.14 / 0 / 19 / 19 | `lib`：`joint::record::tests::joint_resume_configuration_keeps_all_trajectory_fields` | 7.543 / 0.00 / 0 / 2 / 9 |
| GC11 | `test:joint_train`：`resume_rejects_trajectory_changes_before_writing` | 55.262 / 1.14 / 0 / 19 / 19 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:joint_train`：`resume_rejects_trajectory_changes_before_writing` | 55.262 / 1.14 / 0 / 19 / 19 | `test:joint_train`：`joint_resume_rejection_preserves_all_artifact_bytes` | 21.277 / 0.04 / 0 / 2 / 12 |
| GC11 | `test:joint_train`：`resume_rejects_trajectory_changes_before_writing` | 55.262 / 1.14 / 0 / 19 / 19 | `test:joint_train`：`continuous_and_resumed_training_match_all_weights_states_losses_and_outputs` | 42.379 / 1.32 / 0 / 104 / 38 |
| GC11 | `test:pst_train`：`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run` | 8.723 / 0.04 / 0 / 18 / 17 | `lib`：`pst::record::tests::pst_resume_configuration_keeps_all_trajectory_fields` | 7.605 / 0.00 / 0 / 2 / 3 |
| GC11 | `test:pst_train`：`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run` | 8.723 / 0.04 / 0 / 18 / 17 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:pst_train`：`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run` | 8.723 / 0.04 / 0 / 18 / 17 | `test:pst_train`：`pst_resume_rejection_preserves_all_artifact_bytes` | 7.105 / 0.00 / 0 / 2 / 9 |
| GC11 | `test:pst_train`：`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run` | 8.723 / 0.04 / 0 / 18 / 17 | `test:pst_train`：`continuous_two_epochs_equal_one_plus_resume_in_weights_moments_and_logs` | 11.457 / 0.74 / 0 / 74 / 70 |
| GC11 | `test:spill`：`resume_rejects_a_changed_bucket_count` | 55.234 / 0.60 / 0 / 12 / 20 | `lib`：`nnue::train::record::tests::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 8.262 / 0.00 / 0 / 1 / 2 |
| GC11 | `test:train_cli`：`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts` | 72.234 / 0.96 / 0 / 12 / 11 | `lib`：`nnue::train::record::tests::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 8.262 / 0.00 / 0 / 1 / 2 |
| GC11 | `test:train_cli`：`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts` | 72.234 / 0.96 / 0 / 12 / 11 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:train_cli`：`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts` | 72.234 / 0.96 / 0 / 12 / 11 | `test:train_cli`：`nnue_resume_rejection_preserves_all_artifact_bytes` | 7.789 / 0.00 / 0 / 2 / 7 |
| GC11 | `test:train_cli`：`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts` | 72.188 / 0.69 / 0 / 7 / 10 | `lib`：`nnue::train::record::tests::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 8.262 / 0.00 / 0 / 1 / 2 |
| GC11 | `test:train_cli`：`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts` | 72.188 / 0.69 / 0 / 7 / 10 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 5.363 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:train_cli`：`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts` | 72.188 / 0.69 / 0 / 7 / 10 | `lib`：`nn::checkpoint::tests::configuration_reports_which_required_field_is_missing` | 4.969 / 0.00 / 0 / 1 / 0 |
| GC11 | `test:train_cli`：`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts` | 72.188 / 0.69 / 0 / 7 / 10 | `test:train_cli`：`nnue_resume_rejection_preserves_all_artifact_bytes` | 7.789 / 0.00 / 0 / 2 / 7 |
| GC12 | `test:calibration`：`all_six_class_attributes_are_required_to_match` | 6.434 / 0.02 / 0 / 8 / 9 | `lib`：`data::calibration::tests::calibration_matches_all_six_teacher_class_attributes` | 7.531 / 0.00 / 0 / 2 / 1 |
| GC12 | `test:calibration`：`all_six_class_attributes_are_required_to_match` | 6.434 / 0.02 / 0 / 8 / 9 | `test:calibration`：`pst_calibration_failure_keeps_cause_without_creating_output` | 6.066 / 0.00 / 0 / 2 / 3 |
| GC12 | `test:calibration`：`invalid_calibrations_fail_before_training_and_keep_typed_causes` | 6.734 / 0.03 / 0 / 13 / 14 | `lib`：`data::calibration::tests::calibration_rejects_invalid_scale_with_entry_number` | 7.270 / 0.00 / 0 / 2 / 1 |
| GC12 | `test:calibration`：`invalid_calibrations_fail_before_training_and_keep_typed_causes` | 6.734 / 0.03 / 0 / 13 / 14 | `lib`：`data::calibration::tests::calibration_distinguishes_duplicate_missing_and_unexpected_classes` | 7.344 / 0.00 / 0 / 2 / 1 |
| GC12 | `test:calibration`：`invalid_calibrations_fail_before_training_and_keep_typed_causes` | 6.734 / 0.03 / 0 / 13 / 14 | `lib`：`data::calibration::tests::calibration_preserves_raw_json_decode_error` | 7.285 / 0.00 / 0 / 2 / 4 |
| GC12 | `test:calibration`：`invalid_calibrations_fail_before_training_and_keep_typed_causes` | 6.734 / 0.03 / 0 / 13 / 14 | `test:calibration`：`pst_calibration_failure_keeps_cause_without_creating_output` | 6.066 / 0.00 / 0 / 2 / 3 |
| GC12 | `test:calibration`：`reordered_inputs_match_by_attributes_and_allow_zero_lambda_without_entries` | 7.746 / 0.16 / 0 / 25 / 46 | `lib`：`data::calibration::tests::reordered_inputs_match_by_attributes_and_allow_zero_lambda_without_entries` | 7.492 / 0.00 / 0 / 4 / 4 |
| GC13 | `test:train_cli`：`rules_are_parsed_and_checked_for_every_teacher` | 53.664 / 1.21 / 0 / 9 / 14 | `lib`：`nnue::train::store::tests::rules_are_checked_for_every_teacher_including_the_second` | 8.074 / 0.00 / 0 / 6 / 9 |
| GC13 | `test:train_cli`：`rules_are_parsed_and_checked_for_every_teacher` | 53.664 / 1.21 / 0 / 9 / 14 | `lib`：`nnue::train::record::tests::resume_configuration_normalizes_named_and_coded_rules` | 6.980 / 0.00 / 0 / 1 / 0 |
| GC13 | `test:train_cli`：`rules_are_parsed_and_checked_for_every_teacher` | 53.664 / 1.21 / 0 / 9 / 14 | `test:train_cli`：`training_checks_teachers_against_explicit_nondefault_rules` | 51.469 / 0.62 / 0 / 6 / 9 |
| GC28 | `lib`：`nn::checkpoint::tests::checkpoint_reader_rejects_zip_corruption_with_the_existing_errors` | 5.816 / 0.00 / 0 / 1 / 0 | `lib`：`nn::checkpoint::tests::checkpoint_reader_rejects_zip_corruption_with_the_existing_errors` | 5.852 / 0.00 / 0 / 1 / 0 |
| GC28 | `test:fm_train`：`checkpoint_rejects_corruption_and_output_directory_must_be_empty` | 44.984 / 0.69 / 0 / 12 / 22 | `lib`：`nn::checkpoint::tests::checkpoint_rejects_mismatched_model_kind_before_arrays` | 5.883 / 0.00 / 0 / 1 / 0 |
| GC28 | `test:fm_train`：`checkpoint_rejects_corruption_and_output_directory_must_be_empty` | 44.984 / 0.69 / 0 / 12 / 22 | `test:fm_train`：`fm_checkpoint_rejects_crc_corruption_and_another_model_kind` | 16.109 / 0.09 / 0 / 1 / 0 |
| GC28 | `test:fm_train`：`checkpoint_rejects_corruption_and_output_directory_must_be_empty` | 44.984 / 0.69 / 0 / 12 / 22 | `test:fm_train`：`nonempty_output_without_checkpoint_is_rejected_and_untouched` | 8.328 / 0.00 / 0 / 2 / 3 |
| GC28 | `test:fm_train`：`checkpoint_rejects_corruption_and_output_directory_must_be_empty` | 44.984 / 0.69 / 0 / 12 / 22 | `test:fm_train`：`fm_training_accepts_existing_empty_output_directory` | 26.461 / 0.34 / 0 / 6 / 12 |
| GC29 | `lib`：`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor` | 4.781 / 0.00 / 0 / 1 / 0 | `lib`：`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor` | 4.602 / 0.00 / 0 / 1 / 0 |
| GC29 | `test:train_cli`：`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input` | 6.094 / 0.00 / 4 / 1 / 0 | `bin:minase-trainer`：`tests::layerstack_commands_parse_required_teacher_scale_in_process` | 4.621 / 0.00 / 0 / 1 / 0 |
| GC29 | `test:train_cli`：`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input` | 6.094 / 0.00 / 4 / 1 / 0 | `test:train_cli`：`invalid_teacher_scale_exits_before_reading_input` | 6.539 / 0.00 / 1 / 1 / 0 |
