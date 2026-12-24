# 学習器`minase-trainer`の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、学習器`minase-trainer`の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の5つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| TR1 | 学習器minase-trainerのNNUEの構造別の実装（layerstack、simple、gpu、bench） | 89→90 |
| TR2 | 学習器minase-trainerのNNUEの補正の当てはめ、学習の進行、スケジュール、およびFM、joint、PSTの各学習 | 80→81 |
| TR3 | 学習器minase-trainerの教師データの読み込み（data/）、AlphaZero型のネットの補助（nn/）、診断（diagnostics/） | 61→62 |
| TR4 | 学習器minase-trainerの統合テストのうち、data、spill、train_cli、diagnostics、calibrationほか | 84→83 |
| TR5 | 学習器minase-trainerの統合テストのうち、fm、joint_train、nn、pst、simpleほか | 73→73 |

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
| A TR1-01 | 補強または書き直し | `crates/minase-trainer/src/nnue/simple/bench/tests.rs`の`skip_fractions_distinguish_previous_present_and_cumulative_marks` | 残件 |
| A TR1-02 | 補強または書き直し | `crates/minase-trainer/src/nnue/simple/gpu/training_tests.rs`の`gpu_validation_interval_does_not_change_training` | 適用 |
| A TR1-03 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/gpu/tests.rs`の`gpu_forward_backward_validation_and_repeat_bits` | 適用 |
| A TR1-04／B TR1-06 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/commands.rs`の`equivalence_comparator_rejects_excess_errors_and_nonfinite_values` | 残件 |
| A TR1-05 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/tests.rs`の`quantization_report_has_signed_absolute_maximum_errors_and_saturation`、`crates/minase-trainer/src/nnue/simple/tests.rs`の`exported_network_matches_integer_equations_and_folds_unseen_buckets` | 適用 |
| A TR1-06 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/tests.rs`の`checkpoint_reads_own_keys_and_resumes_with_same_next_update`、`crates/minase-trainer/src/nnue/simple/tests.rs`の`checkpoint_round_trip_preserves_next_update_bits` | 適用 |
| A TR1-07 | 補強または書き直し | `crates/minase-trainer/src/nnue/simple/tests.rs`の`checkpoint_restores_missing_marks_but_rejects_malformed_marks` | 適用 |
| A TR1-08／B TR1-05 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/bench/tests.rs`の`layerstack_cpu_bench_reports_backward_and_optimizer_intervals`、`crates/minase-trainer/src/nnue/simple/bench/tests.rs`の`simple_cpu_bench_reports_backward_and_optimizer_intervals` | 残件 |
| A TR1-09／B TR1-03 | 補強または書き直し | `crates/minase-trainer/src/nnue/bench/tests.rs`の`bench_supply_time_excludes_measured_updates` | 一部適用 |
| B TR1-01 | 補強または書き直し | `crates/minase-trainer/src/nnue/simple/gpu/training_tests.rs`の`gpu_resume_inside_epoch_is_bit_identical`、`cpu_marked_and_legacy_resume_match_uninterrupted_training` | 適用 |
| B TR1-02 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/gpu/tests.rs`の`cuda_sources_match_the_available_nvrtc_environment` | 残件 |
| B TR1-04 | 補強または書き直し | `crates/minase-trainer/src/nnue/bench/tests.rs`の`bench_report_keeps_transfer_milliseconds_separate_from_compute` | 適用 |
| B TR1-07 | 補強または書き直し | `crates/minase-trainer/src/nnue/layerstack/tests.rs`の`time_limit_before_initial_validation_exits_incomplete_without_network` | 一部適用 |
| A TR2-01 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/input/tests/fit.rs`の`fit_reloads_both_serialized_networks_and_scores_the_decision_games`、`aliased_teacher_paths_are_rejected_before_fitting` | 適用 |
| A TR2-02／B TR2-04 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/tests.rs`の`unsupported_network_is_rejected_before_loading_teachers` | 適用 |
| A TR2-03／B TR2-03 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/tests.rs`の`regularization_has_finite_precision_and_no_duplicates` | 適用 |
| A TR2-04／B TR2-02 | 補強または書き直し、統合 | `crates/minase-trainer/src/nnue/fit_correction/input/tests.rs`の`duplicate_seeds_and_mixed_sources_fail_at_the_header`、`ingest_rejects_duplicate_seeds_and_mismatched_teacher_identity`、`teacher_identity_uses_the_commit_value_and_the_search_budget`ほか1件 | 適用 |
| A TR2-05 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/input/tests.rs`の`a_human_opening_or_empty_split_stops_the_fit`、`ingest_rejects_a_human_opening`、`fitting_requires_each_of_the_three_splits_to_be_nonempty` | 適用 |
| A TR2-06 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/regression/tests.rs`の`fit_rows_apply_phase_once_and_normalize_per_game`、`loss_averages_positions_within_each_game` | 適用 |
| A TR2-07 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/table/tests.rs`の`deltas_follow_owner_rank_reflection_and_round_to_even` | 適用 |
| A TR2-08／B TR2-01 | 補強または書き直し | `crates/minase-trainer/src/fm/train/tests.rs`の`first_five_embedding_gradients_distinguish_zero_and_nonzero`、`crates/minase-trainer/src/joint/train/tests.rs`の`first_five_coefficient_gradients_distinguish_zero_and_nonzero`、`first_five_gradients_reject_each_all_zero_group_independently` | 適用 |
| A TR2-09 | 補強または書き直し | `crates/minase-trainer/src/nnue/train/mod.rs`の`validation_patience_stops_at_the_configured_count` | 適用 |
| A TR2-10／B TR2-08 | 補強または書き直し | `crates/minase-trainer/src/nnue/train/args/tests.rs`の`bucket_arguments_check_memory_and_spill_boundaries` | 適用 |
| A TR2-11 | 補強または書き直し | `crates/minase-trainer/src/nnue/train/record/tests.rs`の`nnue_resume_settings_include_bucket_count_and_exclude_budget` | 適用 |
| A TR2-12 | 補強または書き直し | `crates/minase-trainer/src/nnue/train/record/tests.rs`の`resume_configuration_normalizes_named_and_coded_rules` | 見送り |
| A TR2-13／B TR2-10 | 削除 | `crates/minase-trainer/src/nnue/train/mod.rs`の`cumulative_elapsed_includes_previous_and_current_training` | 適用 |
| B TR2-05 | 補強または書き直し | `crates/minase-trainer/src/nnue/fit_correction/tests.rs`の`output_directory_is_checked_before_reading_inputs` | 適用 |
| B TR2-06 | 統合 | `crates/minase-trainer/src/nnue/fit_correction/tests.rs`の`writes_three_new_files_and_refuses_an_existing_directory` | 見送り |
| B TR2-07 | 統合 | `crates/minase-trainer/src/nnue/fit_correction/tests.rs`の`malformed_counts_name_the_input_and_preserve_the_cause`、`malformed_weights_name_the_input_and_preserve_the_cause`、`teacher_errors_name_the_input_and_preserve_the_cause` | 見送り |
| B TR2-09 | 補強または書き直し | `crates/minase-trainer/src/nnue/train/mod.rs`の`superbatch_record_reports_positions_per_training_second` | 適用 |
| A TR3-01／B TR3-01 | 補強または書き直し | `crates/minase-trainer/src/data/calibration/tests.rs`の`calibration_rejects_invalid_scale_with_entry_number`、`calibration_distinguishes_duplicate_missing_and_unexpected_classes`、`calibration_matches_all_six_teacher_class_attributes` | 適用 |
| A TR3-02 | 補強または書き直し | `crates/minase-trainer/src/data/spill.rs`の`epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries`、`truncation_at_record_boundary_and_inside_record_is_spill_error`、`overflow_and_deadline_never_return_partial_epochs` | 一部適用 |
| A TR3-03 | 補強または書き直し | `crates/minase-trainer/src/diagnostics/network.rs`の`reads_both_architectures_and_rejects_malformed_inputs` | 適用 |
| A TR3-04／B TR3-03 | 補強または書き直し | `crates/minase-trainer/src/diagnostics/network.rs`の`direct_supports_integer_evaluation_but_has_no_float_checkpoint` | 一部適用 |
| A TR3-05 | 補強または書き直し | `crates/minase-trainer/src/diagnostics/nnue_moves.rs`の`terminal_moves_never_reach_the_static_evaluator`、`terminal_moves_are_counted_but_excluded_from_delta_statistics` | 一部適用 |
| A TR3-06／B TR3-04 | 補強または書き直し | `crates/minase-trainer/src/diagnostics/nnue_removal/tests.rs`の`integer_removals_compare_deltas_in_the_original_perspective`、`integer_removals_count_terminal_prince_removal_without_evaluating` | 適用 |
| A TR3-07 | 補強または書き直し | `crates/minase-trainer/src/diagnostics/statistics.rs`の`linear_percentiles_and_population_standard_deviation` | 適用 |
| A TR3-08 | 補強または書き直し | `crates/minase-trainer/src/nn/checkpoint.rs`の`array_schema_rejects_missing_extra_type_and_shape`、`mask_rejects_non_boolean_bytes_and_wrong_shape` | 一部適用 |
| A TR3-09 | 補強または書き直し | `crates/minase-trainer/src/nn/checkpoint.rs`の`configuration_reports_which_required_field_is_missing`、`checkpoint_rejects_mismatched_model_kind_before_arrays`、`checkpoint_rejects_mismatched_model_kind` | 一部適用 |
| A TR3-10 | 補強または書き直し | `crates/minase-trainer/src/nn/checkpoint.rs`の`failed_stream_does_not_replace_the_committed_checkpoint` | 適用 |
| A TR3-11 | 補強または書き直し | `crates/minase-trainer/src/nn/pipeline.rs`の`fixed_workers_build_ahead_but_consume_in_order_with_bounded_storage` | 残件 |
| B TR3-05 | 補強または書き直し | `crates/minase-trainer/src/nn/checkpoint.rs`の`configuration_classifies_field_mismatches` | 残件 |
| A TR4-01／B TR4-01 | 補強または書き直し | `crates/minase-trainer/tests/train_cli.rs`の`required_arguments_and_numeric_domains_are_checked_before_input` | 適用 |
| A TR4-02 | 補強または書き直し | `crates/minase-trainer/tests/spill.rs`の`spill_store_matches_the_in_memory_dataset_bit_for_bit` | 適用 |
| A TR4-03 | 補強または書き直し | `crates/minase-trainer/tests/diagnostics.rs`の`distribution_preserves_python_schema_order_statistics_and_identities` | 適用 |
| A TR4-04 | 補強または書き直し | `crates/minase-trainer/tests/diagnostics.rs`の`distribution_sampling_is_deterministic_and_invalid_inputs_create_no_report`、`distribution_with_an_empty_phase_band_rejects_without_creating_a_report` | 適用 |
| A TR4-05 | 補強または書き直し | `crates/minase-trainer/tests/train_cli.rs`の`cpu_validation_interval_does_not_change_training`、`gpu_validation_interval_does_not_change_training` | 適用 |
| A TR4-06 | 補強または書き直し | `crates/minase-trainer/tests/train_cli.rs`の`training_report_matches_selected_network_and_samples` | 適用 |
| A TR4-07 | 補強または書き直し | `crates/minase-trainer/tests/calibration.rs`の`calibration_cli_requires_inputs_output_and_paired_lookahead` | 適用 |
| A TR4-08 | 補強または書き直し | `crates/minase-trainer/tests/identity.rs`の`network_identity_hashes_header_and_payload_for_all_formats` | 適用 |
| A TR4-09／B TR4-05 | 補強または書き直し、統合 | `crates/minase-trainer/tests/spill.rs`の`bucket_overflow_reports_the_bucket_its_count_the_limit_and_b`、`epoch_reports_the_lowest_bucket_when_multiple_exceed_the_limit`、`epoch_overflow_reports_the_lowest_bucket_and_cleans_up` | 適用 |
| A TR4-10 | 補強または書き直し | `crates/minase-trainer/tests/calibration.rs`の`search_bounds_warn_once_per_class_and_are_recorded_without_stopping` | 適用 |
| A TR4-11／B TR4-03 | 補強または書き直し | `crates/minase-trainer/tests/spill.rs`の`bucket_assigner_preserves_high_bucket_numbers` | 一部適用 |
| B TR4-02 | 補強または書き直し | `crates/minase-trainer/tests/spill.rs`の`cpu_spill_training_resumed_mid_epoch_matches_the_uninterrupted_run` | 撤回（集計外） |
| B TR4-04 | 補強または書き直し | `crates/minase-trainer/tests/spill.rs`の`missing_or_non_directory_scratch_dir_fails_before_training` | 撤回（集計外） |
| A TR5-01 | 補強または書き直し | `crates/minase-trainer/tests/pst_compare.rs`の`comparison_records_calibration_source_multiplier_bounds_and_inactive_classes` | 適用 |
| A TR5-02 | 補強または書き直し | `crates/minase-trainer/tests/pst_compare.rs`の`seeded_sampling_is_without_replacement_and_applies_the_cap_per_band` | 適用 |
| A TR5-03／B TR5-02 | 補強または書き直し | `crates/minase-trainer/tests/pst_compare.rs`の`synthetic_mnsd_preserves_bands_artifacts_promotions_and_deterministic_output`、`article_18_1_synthetic_mnsd_retains_legal_promotions_and_diagnostic_artifacts` | 適用 |
| A TR5-04 | 補強または書き直し | `crates/minase-trainer/tests/pst_compare.rs`の`removing_the_promoted_kirin_trigger_keeps_its_restore_failure` | 適用 |
| A TR5-05 | 補強または書き直し | `crates/minase-trainer/tests/pst.rs`の`pst_checkpoint_roundtrip_validates_progress_padding_and_corruption` | 適用 |
| A TR5-06 | 補強または書き直し | `crates/minase-trainer/tests/fm_train.rs`の`continuous_and_resumed_training_match_weights_moments_losses_and_exports`、`crates/minase-trainer/tests/joint_train.rs`の`continuous_and_resumed_training_match_all_weights_states_losses_and_outputs`、`crates/minase-trainer/tests/pst_train.rs`の`continuous_two_epochs_equal_one_plus_resume_in_weights_moments_and_logs` | 適用 |
| A TR5-07／B TR5-01 | 補強または書き直し | `crates/minase-trainer/tests/fm_train.rs`の`fm_checkpoint_rejects_crc_corruption_and_another_model_kind` | 適用 |
| A TR5-08 | 補強または書き直し | `crates/minase-trainer/tests/pst.rs`の`ties_to_even_and_npz_preserve_endpoints_and_metadata`、`crates/minase-trainer/tests/simple.rs`の`memory_and_spill_preserve_anchor_error_origin_and_skip_valueless_entries` | 適用 |
| A TR5-09 | 補強または書き直し | `crates/minase-trainer/tests/simple.rs`の`simple_check_and_bench_reject_invalid_scale_before_loading` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| TR-G01 | TR1 | エポック途中から再開する標本の位置。先頭と再開位置で特徴または教師値が異なる固定標本を使い、`crates/minase-trainer/src/nnue/train/mod.rs:470-512`のオフセットを0に変えた変異を検出する。 | `docs/guides/nnue-training-operations.md:155,224`、`crates/minase-trainer/src/nnue/simple/gpu/training_tests.rs:40-60,132-151`、`crates/minase-trainer/src/nnue/train/mod.rs:470-512` | 層1 | A |
| TR-G02 | TR1 | Simpleのチェックポイントで進捗と更新数が一致しない場合の拒否。両構造で、負または非有限の累積時間、更新数不一致、保存設定と最適化器の係数不一致を独立に与える。 | `docs/adr/store-trainer-checkpoints-as-npz.md:17-21`、`crates/minase-trainer/src/nnue/simple/checkpoint.rs:93-112`、`crates/minase-trainer/src/nnue/layerstack/checkpoint.rs:65-78` | 層1 | A |
| TR-G03 | TR1 | Simpleのチェックポイント復号における構造、特徴集合、幅、出力除数、規則の不整合の拒否。ヘッダだけのNPZで、範囲外や奇数の`width`（`0, 1, 3, 1026`）、`architecture`・`feature_set`不一致、非有限`teacher_scale`、`fv_scale`不一致、不正`rules`を検査する。 | `crates/minase-trainer/src/nnue/simple/checkpoint.rs:166-181`、`docs/guides/file-formats.md:106`、`docs/guides/evaluation-nnue.md:455-463`、`crates/minase-trainer/src/nnue/simple/checkpoint.rs:169-186` | 層1 | A、B |
| TR-G04 | TR1 | Simpleの公開更新での倍率異常と幅不一致に対する原子性。検査失敗時に重みと最適化器を変更しないことを、係数の単体検査、更新数の桁あふれ、末尾の数値異常、幅2の実更新での倍率異常と異なる幅の勾配で確かめる。 | `crates/minase-trainer/src/nnue/simple/optimizer.rs:108-133` | 層1 | A |
| TR-G05 | TR1 | Simpleの教師尺度の両端と出力除数の定義域検査。`Scale::new`に、除数が1と`i32::MAX`になる値、その外側（`K_t >= 16257.0`で`m = 0`、ごく小さい正の数で`m > i32::MAX`）、非有限・負数、境界`16256.0`を与える。 | `docs/guides/nnue-training.md:224-230`、`crates/minase-trainer/src/nnue/simple/model.rs:15-27`、`docs/guides/nnue-training.md:232-238`、`docs/guides/evaluation-nnue-objective.md:54-56`、`crates/minase-trainer/src/nnue/simple/model.rs:15-27` | 層1 | A、B |
| TR-G06 | TR1 | Simpleの外部特徴と教師値、参照計算（`Features`、`forward`、`loss`、`backward`）での不正入力と非有限重みの拒否。発火数超過（`145`超過）、範囲外の行番号（`964,224`以上）、異なる特徴集合、空入力、教師数不一致、範囲外または非有限の教師値、`NaN`重みを検査する。 | `crates/minase-trainer/src/nnue/simple/reference.rs:12-21,31-44,140-151`、`crates/minase-trainer/src/nnue/simple/reference.rs:12-20,31-35,107,139-149` | 層1 | A、B |
| TR-G07 | TR1 | GPU転送環の入力拒否後の状態。容量超過、特徴集合違い、未充填の面、投入後の所有権移転をそれぞれ拒否し、その後も有効な入力を正しく処理できることをGPU実機で確認する。部分転送失敗後の再利用の拒否も確かめる。 | `crates/minase-trainer/src/nnue/gpu/ring.rs:137-140,250-256,294-341` | 層1 | A |
| TR-G08 | TR1 | Simpleのbenchで準備更新を反映した初回の勾配消去率。準備更新と最初の計測更新の出現行を変え、前者の行数が初回の消去率に使われることを確かめる。 | `docs/adr/skip-unchanged-simple-first-layer-rows-in-adamw-and-gradient-clearing.md:18-20`、`crates/minase-trainer/src/nnue/simple/bench.rs:285-287,298-303` | 層1 | A |
| TR-G09 | TR1 | benchのGPUメモリの内訳。集計テストで`device_array_bytes`、`gpu_memory_used_bytes`、`gpu_memory_total_bytes`の対応を確かめる。 | `docs/guides/nnue-training-operations.md:265-266`、`crates/minase-trainer/src/nnue/bench/tests.rs:175-185` | 層1 | A |
| TR-G10 | TR1 | benchの最小更新数未満、不正`--batch`、訓練集合不足の拒否。更新数1と2、満杯の1バッチに1局面足りない場合とちょうど満たす場合を区別し、GPU起動や実更新を拒否条件の検査に使わない。`--steps < 2`と不正`--batch`も拒否する。 | `docs/guides/nnue-training-operations.md:259-261`、`crates/minase-trainer/src/nnue/layerstack/bench.rs:ここでの判定はrun冒頭`、`crates/minase-trainer/src/nnue/simple/bench.rs:196-215`、`docs/guides/nnue-training-operations.md:251-254`、`crates/minase-trainer/src/nnue/layerstack/bench.rs:64-82`、`crates/minase-trainer/src/nnue/simple/bench.rs:202-220` | 層1 | A、B |
| TR-G11 | TR1 | Simpleの`--validation-patience`指定時における`best.npz`からの重み書き出しとsuperbatch番号照合。`checkpoint: Some((source, superbatch))`を通すテストがなく、常に最終重みを書き出しても検出できない。 | `docs/guides/nnue-training.md:309,375`、`crates/minase-trainer/src/nnue/simple/trainer.rs:280-296`、`crates/minase-trainer/tests/train_cli.rs:200` | 層1 | B |
| TR-G12 | TR1 | `training.jsonl`に記録する構造固有の`statistics`の各数値。LayerStackの`psqt_movement`（埋め草行除外と`K_o`換算）・`sign_accuracy`（引き分けのみでの`null`を含む）・`nonlinear_std_cp`・4種の飽和率と、Simpleの3種の飽和率の値を照合する。 | `docs/guides/nnue-training.md:346-352`、`crates/minase-trainer/src/nnue/layerstack/trainer.rs:249-287`、`crates/minase-trainer/src/nnue/simple/trainer.rs:243-260` | 層1 | B |
| TR-G13 | TR1 | `Device::new`・`HostBuffer::fill`・`HostRing::upload`の契約違反入力の拒否。`ordinal > i32::MAX as usize`、特徴集合不一致、空バッチ、容量超過を拒否する。 | `crates/minase-trainer/src/nnue/gpu/device.rs:24-27`、`crates/minase-trainer/src/nnue/gpu/ring.rs:133-136,286-288` | 層1 | B |
| TR-G14 | TR2 | 未確定の更新を時間切れで破棄すること。最適化器が確定済み更新数より先へ進んだ場合の保存経路で、重み、モーメント、更新数を確定状態から変えず、累積時間だけを更新することを両構造で確かめる。 | `crates/minase-trainer/src/nnue/train/mod.rs:14-15,27-30` | 層1 | A |
| TR-G15 | TR2 | 訓練用、選択用、判定用の取り違えの防止。補正コマンドで、判定用の結果だけを変えても係数と選択したτが変わらず、判定損失だけが変わることを確かめる。 | `docs/guides/nnue-fit-correction.md:75-90` | 層1 | A |
| TR-G16 | TR2 | 再開時に確定済みのログの欠落と破損を拒否すること。初回の検証損失欠落、連番の欠落、負の損失、確定行の不足を個別に与え、拒否時に元のファイルが変わらないことを確認する。 | `crates/minase-trainer/src/nnue/train/record.rs:193-232` | 層1 | A |
| TR-G17 | TR2 | 補正用の複数手の教師で、実際の局面と手番を対応させること。`Dataset::ingest`に局面ごとに評価が変わる連続手順を与え、開始手数、選ばれた着手前の局面、勝敗の反転、末尾局面の度数を照合する。 | `docs/plans/archived/nnue-fit-correction.md:104-115,147-151` | 層1 | A |
| TR-G18 | TR2 | NNUEの予算短縮時、および再開で`--superbatches`を未検証の完了済みsuperbatchまで短縮したときの最終検証の補完。確定ログに検証をしていない最終行を置き、訓練時の記録を維持し、検証統計と累積時間だけを更新することを確かめる。 | `crates/minase-trainer/src/nnue/train/record.rs:235-261`、`docs/guides/nnue-training.md:291,340`、`crates/minase-trainer/src/nnue/train/mod.rs:626-649`、`crates/minase-trainer/src/nnue/train/record.rs:233-261` | 層1 | A、B |
| TR-G19 | TR2 | 補正用教師の終局理由4種類（通常終局、評価値裁定、3手詰め裁定、手数上限）を全入力について集計すること。回帰候補がなかった対局も集計に残す。 | `docs/plans/archived/nnue-fit-correction.md:87,95`、`input/tests.rs:157` | 層1 | A |
| TR-G20 | TR2 | 補正の集計に入力順と度数の出典を残すこと。異なる種の教師2本で、`data`の順序、`kinds`の順序、外部度数ファイルのハッシュまたは訓練由来の表示、`horse.mean`の整数単位を確認する。 | `docs/guides/nnue-fit-correction.md:101-112,121-131`、`crates/minase-trainer/src/nnue/fit_correction/mod.rs:11-33` | 層1 | A |
| TR-G21 | TR2 | NNUEの学習区間をエポック境界で合算すること。異なる更新数、損失、最初と最後の倍率を持つ2区間で、初回倍率、末尾倍率、局面数、損失の総和とメモリの最大値を照合する。 | `crates/minase-trainer/src/nnue/train/mod.rs:3-9`、`crates/minase-trainer/src/nnue/train/pipeline.rs:42-58` | 層1 | A |
| TR-G22 | TR2 | 同時学習（`joint::train`）における早期終了と予算終了の停止理由の優先順判定。FMとPSTと同じ判定を複製した箇所を、既知の進捗を与えて独立に検査する。 | `crates/minase-trainer/src/joint/train.rs:552-560`、`docs/plans/archived/test-granularity-fixes.md:218`、`crates/minase-trainer/src/joint/train.rs:561-569`、`docs/guides/testing-minase-rules.md:56` | 層1 | A、B |
| TR-G23 | TR2 | 手書き評価の書き出し（`nnue export-handcrafted`）の標準出力3行の契約。実際の出力パス、除数1（`fv_scale`）、保存ファイル全体から独立に計算したSHA-256を順に照合する。 | `crates/minase-trainer/src/nnue/handcrafted.rs:92-99,112-119`、`docs/guides/nnue-training.md:198` | A：層2、B：層1 | A、B |
| TR-G24 | TR2 | 訓練集合の間引き（`--train-subsample`）の解析境界、`games:<k>:<r>`抽出、0件拒否、およびメモリとスピルの一致。`games:<k>:<r>`の対局単位保持、不正書式・境界（`k < 2`, `r >= k`, 非ASCII, `u64`桁あふれ）、抽出後0件の拒否、間引き前の訓練序数によるハッシュを確かめる。 | `docs/guides/nnue-training-operations.md:274-275`、`docs/adr/thin-the-nnue-training-set-at-training-time-by-hash.md`、`crates/minase-trainer/src/data/subsample.rs:12-78`、`crates/minase-trainer/src/nnue/train/subsample.rs:10-95` | 層1 | B |
| TR-G25 | TR2 | `--validation-patience`指定時の検証間隔の再開時固定と予算整除検査。検証で重みを選ぶ場合の`--validation-superbatches`の再開時変更の拒否と、`--superbatches`が`--validation-superbatches`の整数倍でない場合の拒否を確かめる。 | `docs/guides/nnue-training-operations.md:145-146`、`crates/minase-trainer/src/nnue/train/record.rs:84-89`、`docs/guides/nnue-training.md:116`、`crates/minase-trainer/src/nnue/train/args.rs:128-137` | 層1 | B |
| TR-G26 | TR2 | `nnue fit-correction`における終局結果欠落対局の拒否と訓練・判定分割が空の場合の拒否検査。`Outcome::NotFromGame`に対する`Error::MissingOutcome`、`"training"`と`"decision"`分割が空のときの`Error::EmptySplit`を確かめる。 | `crates/minase-trainer/src/nnue/fit_correction/input.rs:167,223-235`、`docs/guides/nnue-fit-correction.md:109` | 層1 | B |
| TR-G27 | TR2 | `nnue fit-correction`のニュートン法における未収束・直線探索失敗の停止。`Error::Direction`、`Error::LineSearch`、`Error::Convergence`（特に正則化なしの較正段で完全分離データが入った場合の停止）を通す。 | `crates/minase-trainer/src/nnue/fit_correction/solver.rs:117-141`、`error.rs:59-64` | 層1 | B |
| TR-G28 | TR2 | `nnue train`の`Args::validate`におけるバッチ上限・更新総数桁あふれ・正値制約の検査。`batch = 0`、`batch = MAX_BATCH_SIZE + 1`、`superbatches * batches_per_superbatch`の`u64`桁あふれ、`validation_sample = 0`、`threads = Some(0)`を拒否する。 | `crates/minase-trainer/src/nnue/train/args.rs:122-145,161-168` | 層1 | B |
| TR-G29 | TR2 | 最上位CLIのコマンド木に`simple`系・`fit-correction`・`export-handcrafted`が組み込まれていることの検査。`nnue {train, check-equivalence, bench-step} simple`、`nnue fit-correction`、`nnue export-handcrafted`を`Cli::try_parse_from`で検証する。 | `crates/minase-trainer/src/main.rs:55-86`、`main/tests.rs:4` | 層1 | B |
| TR-G30 | TR3 | 訓練集合の間引き条件の解析と選択。`games`と`positions`の違い、同一対局の全手の選択（`games:<k>:<r>`）、欠落、余分な欄、非ASCII数字、桁あふれ、`k=2`、`r=k−1`と`r=k`、`k < 2`を確かめる。 | `crates/minase-trainer/src/data/subsample.rs:13-49,70-77`、`docs/guides/nnue-training-operations.md:293`、`docs/guides/nnue-training-operations.md:278-279`、`crates/minase-trainer/src/data/subsample.rs:13-14, 24-48, 69-78`、`crates/minase-trainer/tests/train_cli.rs:437, 639` | 層1 | A、B |
| TR-G31 | TR3 | 間引き前の前処理結果と更新用の局面の分離。同じ複数手の教師でメモリとspillの採用局面、間引き前の訓練序数によるハッシュ、検証集合と尺度の不変、全0件拒否を確かめる。 | `crates/minase-trainer/src/data/spill.rs:475-489,570-573,598-603`、`crates/minase-trainer/src/nnue/train/subsample.rs:15-16,41-80` | 層1 | A |
| TR-G32 | TR3 | spillの複数手の先読み教師の保存。将来の探索値で教師値が実際に変化する対局を使い、訓練、検証、尺度ファイルとメモリ経路の一致を確かめる。 | `docs/adr/use-lookahead-teacher-values.md`、`crates/minase-trainer/src/data/spill.rs:170-184,452-459` | 層1 | A |
| TR-G33 | TR3 | 別ファイルにある同じ人間の棋譜の対局数と対局平均。ファイルをまたぐ同一対局と別対局を区別し、`games`と`bce_game_mean`の両方を`validation`で確認する。 | `crates/minase-trainer/src/diagnostics/pst_statistics.rs:20-24` | 層1 | A |
| TR-G34 | TR3 | 較正ファイルの値を使う場合の訓練局面0件の分類。有効な較正項目が存在しても、非零λで訓練局面のない分類を拒否し、λが0なら訓練局面のない分類を拒否しないことを`resolve`で確かめる。 | `crates/minase-trainer/src/data/calibration.rs:230-236`、`crates/minase-trainer/src/data/error.rs:120-123` | 層1 | A |
| TR-G35 | TR3 | 先読み教師を含む診断の丸め位置。探索値を先にf32へ丸めると教師確率が異なる入力で、診断がf64の先読み値を使い、混合後に一度だけf32へ丸めることを確認する。 | `crates/minase-trainer/src/diagnostics/pst_statistics.rs:105-110,129-138`、`crates/minase-trainer/src/data/mnsd.rs:340-360` | 層1 | A |
| TR-G36 | TR3 | NPZのメタデータの不正な型、形状、JSON。`meta`だけを変更し、非`\|u1`、同じバイト数の二次元配列、不正JSON、進捗の必須欄欠落を区別する。 | `crates/minase-trainer/src/nn/checkpoint.rs:289-305`、`docs/adr/store-trainer-checkpoints-as-npz.md:17-19` | 層1 | A |
| TR-G37 | TR3 | NPY辞書の入力違反。`decode_npy`で、同じキーの重複、必須欄欠落、終端の余分な文字、非ASCII、寸法の数値変換の失敗と積の桁あふれを確かめる。 | `crates/minase-trainer/src/nn/npz.rs:21-26,434-499` | 層1 | A |
| TR-G38 | TR3 | 分布診断の非有限値と長さ不一致、および尺度判定の下側境界。`summarize`の非有限値、`compare_scores`の左右それぞれの非有限値と長さ不一致を拒否し、標準偏差比`[0.9, 1.1]`の下限未満（`0.8999`など）で`"散らばりの尺度を変えた"`を返す。 | `crates/minase-trainer/src/diagnostics/statistics.rs:80-87,124-135`、`crates/minase-trainer/src/diagnostics/mod.rs:50`、`crates/minase-trainer/src/diagnostics/statistics.rs:80-88, 125-132, 160-168` | 層1 | A、B |
| TR-G39 | TR3 | 片側だけにある合法手の集計。`(1,0)`、`(0,2)`と、共通手ごとに異なる差分を使い、片側の検出漏れ、件数の交換、USIキーの取り違えが起きないことを確かめる。 | `crates/minase-trainer/src/diagnostics/nnue_moves.rs:112-117,172-175,192-196` | 層1 | A |
| TR-G40 | TR3 | チェックポイント進捗`Progress::validate`の不変条件検査。`elapsed_seconds`が負または非有限の場合と、`best`が範囲外の場合（`1 <= best.epoch <= epoch`を満たさない場合や`best.validation_loss`が負または非有限の場合）を拒否する。 | `docs/guides/file-formats.md:69-71`、`crates/minase-trainer/src/pst/checkpoint.rs:16-18`、`crates/minase-trainer/src/nn/checkpoint.rs:197-210` | 層1 | B |
| TR-G41 | TR3 | 直接出力ネット`Direct`（`DSA1`）に対する各NNUE診断コマンドの受理と拒否。`diag nnue-distribution`と`diag nnue-moves`で診断でき、`diag nnue-removal`では報告ファイルを作らずに拒否する。 | `docs/adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md:39`、`docs/guides/nnue-training.md:364-366, 379`、`crates/minase-trainer/tests/diagnostics.rs` | 層1または層2 | B |
| TR-G42 | TR3 | `estimate_cp_per_logit`と`compute_lookahead`の非空スライス間の長さ不一致の拒否。`teacher.rs:136`の`scores.len() != results.len()`と`teacher.rs:95`の`games.len() != scores.len()`を削除しても通らないよう、空でないスライス同士で両方向の長さ不一致を与える。 | `crates/minase-trainer/src/data/teacher.rs:88, 94-99, 135-138`、`crates/minase-trainer/src/data/error.rs:93-94, 111-112`、`teacher.rs:526`、`teacher.rs:489` | 層1 | B |
| TR-G43 | TR3 | CPUトポロジーからの既定並列度解決`nn::workers::physical_workers`の解析と下限保証。論理コア重複の除外、1〜2物理コア時の最小値`1`、`physical id`・`core id`欠落時や空入力時のエラーを確かめる。 | `crates/minase-trainer/src/lib.rs:10`、`crates/minase-trainer/src/nn/workers.rs:6-41`、`docs/guides/testing-minase-rules.md:56`、`crates/minase-trainer/src/nnue/options.rs:97-121` | 層1 | B |
| TR-G44 | TR3 | PST比較診断の実数重み読み込み`FloatWeights::read`の`<f8`変換と異常系拒否。`<f8`端点の受理と`f32`変換、端点欠落・形状不一致・未対応dtype・非有限重みの拒否を確かめる。 | `crates/minase-trainer/src/diagnostics/pst_reference.rs:3-4, 125-160` | 層1 | B |
| TR-G45 | TR4 | 間引きで実際に選ばれる局面と対局の同一性、先読み後の適用順序、`B=1`/`B>=2`間の抽出一致、構文・値域の異常系。`games:k:r`が同じ対局の全手をまとめること、複数ファイルに同じ対局番号がある場合の区別、間引き前の訓練集合の序数によるハッシュ、メモリとspillの選択集合の一致、選択0件の拒否を確かめる。 | `docs/guides/nnue-training-operations.md:293-294`、`crates/minase-trainer/src/data/subsample.rs:69-78`、`crates/minase-trainer/src/nnue/train/subsample.rs:11-16,41-86`、`train_cli.rs:480,646`、`docs/guides/nnue-training-operations.md:273-274`、`crates/minase-trainer/src/data/subsample.rs:12-49,69-78`、`crates/minase-trainer/src/nnue/train/subsample.rs:15-16,26-85`、`tests/train_cli.rs:482,652` | 層1 | A、B |
| TR-G46 | TR4 | 同じパス・長さ・ヘッダで教師の本体だけが変わったときのNNUE再開拒否。ファイル全体のSHA-256による設定生成と照合を検査し、別パスへのコピーではなく内容変更だけを与える。 | `docs/guides/nnue-training-operations.md:152`、`crates/minase-trainer/src/nnue/train/record.rs:52-64`、`tests/identity.rs:33` | 層1 | A |
| TR-G47 | TR4 | 未確定更新を含むspill学習の中断と再開。更新途中・検証途中で期限が来た場合に未確定の重みを採用しないことを決定的に検査し、実ファイルの復元を1例確認する。 | `docs/plans/archived/out-of-core-shuffle.md:160`、`docs/guides/nnue-training-operations.md:155-157` | 層1、層2 | A |
| TR-G48 | TR4 | 総更新予算を完了済みの回数まで短縮した場合、および保存済みsuperbatch数まで短縮した場合の最終検証の補完。最後の確定行に検証がない状態から再開し、同じ重み・更新回数を保ったまま検証を追加する。完了済み数を下回る`--superbatches`も拒否する。 | `crates/minase-trainer/src/nnue/train/mod.rs:642-666`、`crates/minase-trainer/src/nnue/train/record.rs:232-236`、`docs/guides/nnue-training-operations.md:130-132`、`crates/minase-trainer/src/nnue/train/mod.rs:308-317,672-699`、`crates/minase-trainer/src/nnue/train/record.rs:235-261` | A：層2、B：層1 | A、B |
| TR-G49 | TR4 | 検証による重み選択を有効にした場合だけ、検証間隔を変更できないこと。選択なしの間隔変更の受理に対し、選択ありの変更拒否を設定比較で検査する。総予算が検証間隔の整数倍でない場合の拒否を`Args::validate`で検査する。 | `docs/guides/nnue-training-operations.md:145-148`、`crates/minase-trainer/src/nnue/train/record.rs:91-96`、`docs/guides/nnue-training.md:104` | 層1 | A |
| TR-G50 | TR4 | 間引き指定の構文と数値領域。`TrainSubsample::from_str`で、欠落・余分な要素、非ASCII数字、u64の桁あふれ、`k<2`、`r>=k`、有効な下端を検査する。 | `crates/minase-trainer/src/data/subsample.rs:13-14,22-50` | 層1 | A |
| TR-G51 | TR4 | bucketの局面数が上限と一致する場合の受理。固定された分配の最大件数をちょうど上限とする成功例で、`>`と`>=`を識別する。 | `docs/guides/nnue-training-operations.md:180-182`、`crates/minase-trainer/src/data/spill.rs:615` | 層1 | A |
| TR-G52 | TR4 | 較正出力で実戦対局の分類だけを除外すること。自己対局と実戦対局を混在させた実ファイルから、自己対局の有効な分類だけが較正JSONに保存されることを確認する。 | `crates/minase-trainer/src/data/calibration.rs:281-283,300-310` | 層2 | A |
| TR-G53 | TR4 | 診断の既存出力を入力処理より前に拒否すること。存在する報告と壊れた入力を同時に与え、`AlreadyExists`と元のバイト列の保持を確認する。 | `crates/minase-trainer/src/diagnostics/mod.rs:47-52,62-68` | 層2 | A |
| TR-G54 | TR4 | 診断の標本数が範囲外のときの拒否と報告を作成しないこと。分布診断の下限2（`sample < 2`）、除去診断の下限1（`sample == 0`）、各母集団の件数上限を検査し、拒否時に報告を作らないことを代表1例で確認する。 | `crates/minase-trainer/src/diagnostics/sample.rs:37-54`、`crates/minase-trainer/src/diagnostics/mod.rs:48-49`、`crates/minase-trainer/src/diagnostics/sample.rs:34-50` | 層1、層2 | A、B |
| TR-G55 | TR4 | NNUE再開時に`--validation-patience`指定下で`--validation-superbatches`の変更を拒否する契約。`validation_patience`省略時の変更許容だけでなく、指定時の拒否を検査する。 | `docs/guides/nnue-training-operations.md:127-128`、`crates/minase-trainer/src/nnue/train/record.rs:76-81`、`src/nnue/train/record/tests.rs:41` | 層1 | B |
| TR-G56 | TR4 | NNUE学習で新規実行の`--output-dir`が非空のときの拒否と、`--resume`と`--output-dir`が別パスを指すときの拒否。 | `docs/guides/nnue-training-operations.md:126`、`crates/minase-trainer/src/nnue/train/mod.rs:34,289-307` | 層1 | B |
| TR-G57 | TR4 | NNUE学習で訓練集合または検証集合が空になるときの拒否。K_tを外部引数で受け取る経路で、訓練0件または検証0件の入力を拒否する。 | `crates/minase-trainer/src/nnue/train/mod.rs:268-272` | 層1 | B |
| TR-G58 | TR4 | NNUE`Args::validate`の引数組合せと値域境界。`buckets == 1`での`--bucket-positions`/`--scratch-dir`併用拒否、`buckets >= 2`での`--bucket-positions`欠落・0拒否、`validation_patience`指定時の非倍数`superbatches`拒否、`planned_steps`の`u64`桁あふれ、`batch`の0と上限超え、`validation_sample == 0`、`threads == Some(0)`、片方だけの先読み引数の拒否を確かめる。 | `crates/minase-trainer/src/nnue/train/args.rs:95-180` | 層1 | B |
| TR-G59 | TR4 | `SpillStore::create`における重複パス・重複シード・空入力・`bucket_positions == 0`・92駒超え局面の拒否。 | `crates/minase-trainer/src/data/spill.rs:17-18,146-148,187-197,251-271`、`docs/guides/testing-minase-rules.md:56` | 層1 | B |
| TR-G60 | TR4 | `nnue bench-step`の`steps < 2`、`batch`範囲外、および訓練局面数が1バッチ未満のときの拒否。 | `docs/guides/nnue-training-operations.md:241-244`、`crates/minase-trainer/src/nnue/layerstack/bench.rs:64-83` | 層1 | B |
| TR-G61 | TR5 | 比較診断で基準と候補の探索用駒価値が異なる場合の拒否。正常なMNPTの1状態だけ値を変え、理由を保存し、標本を作らないことを実ファイルで検査する。「全帯の標本が空の場合の停止とエラー報告保存」も確かめる。 | `docs/guides/pst-training.md:225-234`、`crates/minase-trainer/src/diagnostics/pst_compare.rs:246-251,330-332`、`crates/minase-trainer/src/diagnostics/pst_compare.rs:254-255`、`crates/minase-trainer/src/diagnostics/pst_compare.rs:353〜355`、`crates/minase-trainer/src/diagnostics/pst_compare.rs:483〜485` | A：層2、B：層1 | A、B |
| TR-G62 | TR5 | 推定ではなく指定した教師尺度による診断計算。基準と候補の勝率尺度も異ならせる。 | `crates/minase-trainer/src/diagnostics/pst_statistics.rs:161-169` | 層2 | A |
| TR-G63 | TR5 | 最良エポックと最終エポックが異なる場合の書き出し。異なる正常な`best.npz`と`latest.npz`を直接用意し、学習を追加せず終了する再開経路で、両形式の出力が最良モデル由来であることを検査する。 | `docs/guides/pst-training.md:175-193`、`crates/minase-trainer/src/nn/stopping.rs:1-4` | 層2 | A |
| TR-G64 | TR5 | 再開時の更新回数や保存エポックの矛盾。設定は一致させ、保存した`step`だけを1ずらす場合と、再開予算を保存エポック未満にする場合を分け、拒否と保存物の不変を確認する。 | `crates/minase-trainer/src/pst/train.rs:3-8`、`crates/minase-trainer/src/fm/train.rs:2-3`、`crates/minase-trainer/src/joint/train.rs:2-3` | 層2 | A |
| TR-G65 | TR5 | 新規学習時のPST・jointの非空出力先拒否。既存ファイルのバイト列と一覧の不変を確認する。 | `crates/minase-trainer/src/pst/train.rs:2,164-167`、`crates/minase-trainer/src/joint/train.rs:2,137-140` | 層2 | A |
| TR-G66 | TR5 | 複数入力の一部だけ規則名が一致しない場合の拒否。先頭だけ一致する2ファイルを用意し、それぞれの学習入口で更新前の拒否を確かめる。 | `crates/minase-trainer/src/pst/train.rs:2,103`、`crates/minase-trainer/src/fm/train.rs:2,59`、`crates/minase-trainer/src/joint/train.rs:3,63` | 層2 | A |
| TR-G67 | TR5 | 同時学習の初期FMマスクの不正値・不正形状と、同時学習出力の再入力。`joint::initialize`の公開境界で、マスク値2、形状不一致、5配列の正常なNPZを検査する。 | `crates/minase-trainer/src/joint/model.rs:1-4,57-69` | 層2 | A |
| TR-G68 | TR5 | 量子化誤差がちょうど2 cpの場合の受理。合否を決める段で境界と直上を区別する。比較診断では実数端点を調整した小さな実ファイルでも検査できる。 | `crates/minase-trainer/src/pst/export.rs:100-104`、`crates/minase-trainer/src/fm/export.rs:75-81`、`crates/minase-trainer/src/joint/export.rs:1-3`、`crates/minase-trainer/src/diagnostics/pst_compare.rs:129-135` | 層1 | A |
| TR-G69 | TR5 | PSTの先読み設定が実際の更新に反映されること。異なる探索値を持つ複数手の`GameRecord`を使い、先読みの有無による教師値と更新の差を確認する。 | `docs/guides/pst-training.md:171`、`crates/minase-trainer/src/data/teacher.rs:84-89`、`crates/minase-trainer/tests/common/mnsd.rs:35-39` | 層2 | A |
| TR-G70 | TR5 | `fm::zero_correction_report`の入力境界検査と、FMの指数31を使う補正上界の検査。指数31の受理、32の拒否、不正符号（`-1`と`1`以外）の拒否、`u.len() > FEATURE_COUNT`の拒否を検査する。 | `crates/minase-trainer/src/fm/quantize.rs:95-104`、`crates/minase-trainer/src/fm/quantize.rs:93-101` | 層1 | A、B |
| TR-G71 | TR5 | 同時学習チェックポイントのスキーマ違反および不変条件違反の拒否。異種`kind`、配列の欠落・余分、型や形状の不一致、未観測行や埋め草行の非ゼロモーメント、`step == 0`での非ゼロモーメント、不正な勾配履歴を`joint::Checkpoint::decode`が拒否する。 | `crates/minase-trainer/src/joint/checkpoint.rs:2-31`、`crates/minase-trainer/src/joint/checkpoint.rs:55-97`、`crates/minase-trainer/tests/joint_train.rs:5-10` | 層1 | B |
| TR-G72 | TR5 | FMチェックポイントの不変条件違反の拒否。未観測行および埋め草行（`FEATURE_COUNT`行）の非ゼロモーメント、`step == 0`での非ゼロ初期モーメント、非有限・負・長さ不一致の勾配履歴を拒否する。 | `crates/minase-trainer/src/fm/checkpoint.rs:48-84` | 層1 | B |
| TR-G73 | TR5 | PSTチェックポイント復号時の重み範囲・埋め草行・モーメント不変条件。`[-4096.0, 4095.875]`外の重み、埋め草行`FEATURE_COUNT`の非ゼロ重み・非ゼロモーメント、負の2次モーメント`v`を`pst::Checkpoint::decode`が拒否する。 | `crates/minase-trainer/src/pst/checkpoint.rs:41-52`、`crates/minase-trainer/src/pst/model.rs:124-137`、`crates/minase-trainer/src/pst/model.rs:183-199` | 層1 | B |
| TR-G74 | TR5 | 同時学習の`summary.json`における`initial_position_score`の出力値の検証と、指数30のFMで条件を満たさない場合の書き出し拒否。指数30で1/4にした補正が恒等的に0でなければ書き出しを拒否する分岐を確かめる。 | `crates/minase-trainer/src/joint/record.rs:129-130`、`crates/minase-trainer/tests/joint_train.rs`、`crates/minase-trainer/src/fm/export.rs:98-100`、`crates/minase-trainer/src/joint/export.rs:231` | 前者は層2、後者は層1 | B |
| TR-G75 | TR5 | `Cli`への`nnue train simple`および`nnue bench-step simple`の引数定義の組み込み。`Cli::try_parse_from`で検査する。 | `crates/minase-trainer/src/main.rs:73-87`、`crates/minase-trainer/src/main/tests.rs`、`crates/minase-trainer/tests/simple.rs:105` | 層1 | B |
