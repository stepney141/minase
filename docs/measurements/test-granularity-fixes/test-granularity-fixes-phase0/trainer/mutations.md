# Rustの学習器の基点変異

基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。対象はGC01〜GC09、GC11〜GC13、GC28、GC29の14候補である。
パッチは基点用であり、フェーズ4のコードへは置き換えの意味を保って当て直す。
組Aは基点で検出した判断の変異、組Bは基点の成否を問わず改修後に検出する変異である。
再現手順、点検との対応、および検出を保つ条件は [README.md](README.md) を参照。

## 候補別の集計

| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |
|---|---:|---:|---:|---:|---:|---:|
| GC01 | 3 | 4 | 3 | 4 | 0 | 0 |
| GC02 | 4 | 4 | 7 | 1 | 0 | 0 |
| GC03 | 5 | 1 | 5 | 1 | 0 | 0 |
| GC04 | 3 | 2 | 5 | 0 | 0 | 0 |
| GC05 | 3 | 4 | 5 | 2 | 0 | 0 |
| GC06 | 2 | 1 | 2 | 1 | 0 | 0 |
| GC07 | 2 | 2 | 4 | 0 | 0 | 0 |
| GC08 | 4 | 5 | 7 | 2 | 0 | 0 |
| GC09 | 2 | 6 | 7 | 1 | 0 | 0 |
| GC11 | 4 | 8 | 11 | 1 | 0 | 0 |
| GC12 | 4 | 2 | 6 | 0 | 0 | 0 |
| GC13 | 1 | 2 | 3 | 0 | 0 | 0 |
| GC28 | 2 | 3 | 3 | 2 | 0 | 0 |
| GC29 | 2 | 3 | 4 | 1 | 0 | 0 |
| 合計 | 41 | 47 | 72 | 16 | 0 | 0 |

## GC01

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/data/spill.rs`：`epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries`
- `crates/minase-trainer/tests/spill.rs`：`bucket_assigner_draws_each_bucket_uniformly`、`epochs_preserve_records_across_bucket_and_batch_boundaries`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/data/shuffle.rs`：`BucketAssigner::next`
- `crates/minase-trainer/src/data/spill.rs`：`EpochReader::next_chunk`、`SpillStore::create`
- `crates/minase-trainer/src/nnue/train/args.rs`：`Args::validate`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC01-A1 | `crates/minase-trainer/src/data/spill.rs::SpillStore::create` | storeで上限4096を拒否する。 | [GC01-A1.patch](patches/GC01-A1.patch) | `crates/minase-trainer/tests/spill.rs::spill_store_checks_bucket_count_without_starting_epoch` | bucketファイル、epoch、ネット | 検出（`epochs_preserve_records_across_bucket_and_batch_boundaries`） | 
 | GC01-A2 | `crates/minase-trainer/src/data/spill.rs::EpochReader::next_chunk` | 空bucketで次へ進まず、epochを途中で終える。 | [GC01-A2.patch](patches/GC01-A2.patch) | `crates/minase-trainer/tests/spill.rs::epochs_preserve_records_across_bucket_and_batch_boundaries` | 4096個のbucketファイル、ネット | 検出（`data::spill::tests::epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries`、`epochs_preserve_records_across_bucket_and_batch_boundaries`） | 
 | GC01-A3 | `crates/minase-trainer/src/data/spill.rs::EpochReader::next_chunk` | 末尾の満たないバッチを捨てる。 | [GC01-A3.patch](patches/GC01-A3.patch) | `crates/minase-trainer/tests/spill.rs::epochs_preserve_records_across_bucket_and_batch_boundaries` | 4096個のbucketファイル、ネット | 検出（`data::spill::tests::epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries`、`epochs_preserve_records_across_bucket_and_batch_boundaries`） | 
 | GC01-B1 | `crates/minase-trainer/src/data/shuffle.rs::BucketAssigner::next` | 割り当てたbucket番号をu8に切り詰める。 | [GC01-B1.patch](patches/GC01-B1.patch) | `crates/minase-trainer/tests/spill.rs::bucket_assigner_preserves_high_bucket_numbers` | bucketファイル、epoch、教師データ | 生存 | 
 | GC01-B2 | `crates/minase-trainer/src/nnue/train/args.rs::Args::validate` | 引数側で上限4096を拒否する。 | [GC01-B2.patch](patches/GC01-B2.patch) | `crates/minase-trainer/src/nnue/train/args/tests.rs::bucket_arguments_check_memory_and_spill_boundaries` | bucketファイル、epoch、教師データ | 生存 | 
 | GC01-B3 | `crates/minase-trainer/src/data/spill.rs::SpillStore::create` | storeが上限直後の4097も受理する。 | [GC01-B3.patch](patches/GC01-B3.patch) | `crates/minase-trainer/tests/spill.rs::spill_store_checks_bucket_count_without_starting_epoch` | bucketファイル、epoch、ネット | 生存 | 
 | GC01-B4 | `crates/minase-trainer/src/data/spill.rs::SpillStore::create` | storeがメモリ専用のbucket数1も受理する。 | [GC01-B4.patch](patches/GC01-B4.patch) | `crates/minase-trainer/tests/spill.rs::spill_store_checks_bucket_count_without_starting_epoch` | bucketファイル、epoch、ネット | 生存 | 

## GC02

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/layerstack/tests.rs`：`checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings`、`checkpoint_resume_preserves_next_update_bits`
- `crates/minase-trainer/src/nnue/simple/tests.rs`：`checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/nn/checkpoint.rs`：`Reader::finish`、`Reader::take`
- `crates/minase-trainer/src/nnue/layerstack/checkpoint.rs`：`Checkpoint::read_from`
- `crates/minase-trainer/src/nnue/simple/checkpoint.rs`：`Checkpoint::check_settings`、`Checkpoint::read_from`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC02-A1 | `crates/minase-trainer/src/nnue/simple/checkpoint.rs::Checkpoint::check_settings` | 設定の比較でseedだけを無視する。 | [GC02-A1.patch](patches/GC02-A1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::checkpoint_settings_reject_each_trajectory_change` | 実学習、モデル、子プロセス | 検出（`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays`） | 
 | GC02-A2 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::finish` | 余分な配列を拒否しない。 | [GC02-A2.patch](patches/GC02-A2.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::array_schema_rejects_missing_extra_type_and_shape` | 幅16のモデル、学習、子プロセス | 検出（`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings`、`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays`） | 
 | GC02-A3 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::take` | 要素数が同じ配列のshape違いを見過ごす。 | [GC02-A3.patch](patches/GC02-A3.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::array_schema_rejects_missing_extra_type_and_shape` | 幅16のモデル、学習、子プロセス | 検出（`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings`、`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays`） | 
 | GC02-A4 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::take` | 要素のバイト幅が同じならdtype違いを見過ごす。 | [GC02-A4.patch](patches/GC02-A4.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::array_schema_rejects_missing_extra_type_and_shape` | 幅16のモデル、学習、子プロセス | 検出（`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings`） | 
 | GC02-B1 | `crates/minase-trainer/src/nnue/simple/checkpoint.rs::Checkpoint::read_from` | 復元時に1次モーメントの代わりに2次を読む。 | [GC02-B1.patch](patches/GC02-B1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::checkpoint_round_trip_preserves_next_update_bits` | 幅16のSimple、GPU、子プロセス | 検出（`nnue::simple::tests::checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays`） | 
 | GC02-B2 | `crates/minase-trainer/src/nnue/layerstack/checkpoint.rs::Checkpoint::read_from` | LayerStackで保存名 `psqt` の代わりに `psqt_weights` を要求する。 | [GC02-B2.patch](patches/GC02-B2.patch) | `crates/minase-trainer/src/nnue/layerstack/tests.rs::checkpoint_reads_own_keys_and_rejects_bad_dimensions` | CPU/GPU学習、幅16のSimple | 検出（`nnue::layerstack::tests::checkpoint_resume_preserves_next_update_bits`） | 
 | GC02-B3 | `crates/minase-trainer/src/nnue/layerstack/checkpoint.rs::Checkpoint::read_from` | LayerStackヘッダの幅検査を読み捨てに変える。 | [GC02-B3.patch](patches/GC02-B3.patch) | `crates/minase-trainer/src/nnue/layerstack/tests.rs::checkpoint_rejects_wrong_architecture_features_width_and_scale` | ネットと全重みを持つヘッダ検査、幅16のSimple | 検出（`nnue::layerstack::tests::checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings`） | 
 | GC02-B4 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::take` | 必須配列の欠落を、余分な配列と同じ原因にする。 | [GC02-B4.patch](patches/GC02-B4.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::array_schema_rejects_missing_extra_type_and_shape` | 幅16のモデル、学習、子プロセス | 生存 | 

## GC03

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/simple/tests.rs`：`adam_rejects_unrepresentable_rates_and_step_overflow_without_updates`、`adam_two_steps_groups_and_clipping`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/nnue/simple/optimizer.rs`：`AdamW::update`、`Coefficients::new`、`Coefficients::update`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC03-A1 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::Coefficients::new` | f32への丸めで学習率が0になる入力を受理する。 | [GC03-A1.patch](patches/GC03-A1.patch) | `crates/minase-trainer/src/nnue/simple/optimizer/tests.rs::adam_coefficients_reject_unrepresentable_effective_rates` | 実学習、モデル、子プロセス | 検出（`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates`） | 
 | GC03-A2 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::Coefficients::update` | 2次モーメントの補正に1次用の係数を使う。 | [GC03-A2.patch](patches/GC03-A2.patch) | `crates/minase-trainer/src/nnue/simple/optimizer/tests.rs::adam_scalar_updates_both_moments_and_bias_correction` | 実学習、モデル、子プロセス | 検出（`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates`、`nnue::simple::tests::adam_two_steps_groups_and_clipping`） | 
 | GC03-A3 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::AdamW::update` | 仮想行に後段の係数を適用する。 | [GC03-A3.patch](patches/GC03-A3.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::adam_update_assigns_groups_and_clamps_required_arrays` | 幅16のSimple、GPU、子プロセス | 検出（`nnue::simple::tests::adam_two_steps_groups_and_clipping`） | 
 | GC03-A4 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::AdamW::update` | 更新後の配列のクリップを省く。 | [GC03-A4.patch](patches/GC03-A4.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::adam_update_assigns_groups_and_clamps_required_arrays` | 幅16のSimple、GPU、子プロセス | 検出（`nnue::simple::tests::adam_two_steps_groups_and_clipping`） | 
 | GC03-A5 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::AdamW::update` | 最大stepの次を0へ折り返して処理する。 | [GC03-A5.patch](patches/GC03-A5.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::adam_update_preserves_state_on_step_overflow` | 幅16のSimple、GPU、子プロセス | 検出（`nnue::simple::tests::adam_rejects_unrepresentable_rates_and_step_overflow_without_updates`） | 
 | GC03-B1 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::AdamW::update` | 全要素の事前試算を省き、先頭を変更した後でも後半の異常を返す。 | [GC03-B1.patch](patches/GC03-B1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::adam_update_preserves_weights_moments_and_step_on_late_overflow` | 幅16のSimple、GPU、子プロセス | 生存 | 

## GC04

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/simple/tests.rs`：`checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/nn/checkpoint.rs`：`Reader::mask`
- `crates/minase-trainer/src/nnue/simple/checkpoint.rs`：`Checkpoint::read_from`
- `crates/minase-trainer/src/nnue/simple/optimizer.rs`：`ft_row_requires_update`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC04-A1 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::ft_row_requires_update` | 符号付きゼロのモーメントを正の0と同じ扱いにする。 | [GC04-A1.patch](patches/GC04-A1.patch) | `crates/minase-trainer/src/nnue/simple/optimizer/tests.rs::real_rows_require_marks_for_signed_zero_moments_and_outliers` | 繰り返すNPZ書き出し、幅16のモデル | 検出（`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`） | 
 | GC04-A2 | `crates/minase-trainer/src/nnue/simple/optimizer.rs::ft_row_requires_update` | クリップと同値の行にも印を要求する。 | [GC04-A2.patch](patches/GC04-A2.patch) | `crates/minase-trainer/src/nnue/simple/optimizer/tests.rs::real_rows_require_marks_for_signed_zero_moments_and_outliers` | 繰り返すNPZ書き出し、幅16のモデル | 検出（`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`） | 
 | GC04-A3 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::mask` | 真偽の符号2をtrueとして受理する。 | [GC04-A3.patch](patches/GC04-A3.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::mask_rejects_non_boolean_bytes_and_wrong_shape` | 学習、幅16のモデル | 検出（`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`） | 
 | GC04-B1 | `crates/minase-trainer/src/nnue/simple/checkpoint.rs::Checkpoint::read_from` | 印が存在しても型または形が壊れていれば旧版扱いにする。 | [GC04-B1.patch](patches/GC04-B1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::checkpoint_restores_missing_marks_but_rejects_malformed_marks` | 幅16のモデル、全行分のNPZ再符号化の表 | 検出（`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`） | 
 | GC04-B2 | `crates/minase-trainer/src/nnue/simple/checkpoint.rs::Checkpoint::read_from` | 印つきの形式でも重みから印を再推定して、更新履歴だけを示す行を失う。 | [GC04-B2.patch](patches/GC04-B2.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::checkpoint_round_trips_marks_including_history_only_rows` | 幅16のモデル、学習 | 検出（`nnue::simple::tests::checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members`） | 

## GC05

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/simple/tests.rs`：`cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`
- `crates/minase-trainer/tests/diagnostics.rs`：`simple_removal_includes_prince_and_records_last_royal_removal`
- `crates/minase-trainer/tests/train_cli.rs`：`cpu_records_initial_validation_planned_updates_and_tatara_export`、`validation_exports_best_weights_even_when_training_moves_farther`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/diagnostics/nnue_removal.rs`：`integer_removals`
- `crates/minase-trainer/src/nnue/train/mod.rs`：`Session::advance`、`Session::finish`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC05-A1 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::finish` | 学習の成果物から駒除去の診断を落とす。 | [GC05-A1.patch](patches/GC05-A1.patch) | `crates/minase-trainer/tests/train_cli.rs::training_report_matches_selected_network_and_samples` | 多数の対局、幅16のSimple、診断の子プロセス | 検出（`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`、`cpu_records_initial_validation_planned_updates_and_tatara_export`） | 
 | GC05-A3 | `crates/minase-trainer/src/diagnostics/nnue_removal.rs::integer_removals` | モデルの除去差分だけを除去前から除去後を引いた符号で報告する。 | [GC05-A3.patch](patches/GC05-A3.patch) | `crates/minase-trainer/src/diagnostics/nnue_removal/tests.rs::integer_removals_compare_deltas_in_the_original_perspective` | 実学習、幅16のSimple、診断の子プロセス | 検出（`cpu_records_initial_validation_planned_updates_and_tatara_export`） | 
 | GC05-A4 | `crates/minase-trainer/src/diagnostics/nnue_removal.rs::integer_removals` | 最後の王駒を除く候補を集計から除くが、終局除外数には入れない。 | [GC05-A4.patch](patches/GC05-A4.patch) | `crates/minase-trainer/src/diagnostics/nnue_removal/tests.rs::integer_removals_count_terminal_prince_removal_without_evaluating` | 実学習、幅16のSimple、診断の子プロセス | 検出（`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`、`simple_removal_includes_prince_and_records_last_royal_removal`） | 
 | GC05-B1 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::finish` | 駒除去の診断に選んだ検証標本の先頭1個しか渡さない。 | [GC05-B1.patch](patches/GC05-B1.patch) | `crates/minase-trainer/tests/train_cli.rs::training_report_matches_selected_network_and_samples` | 多数の対局、幅16のSimple、診断の子プロセス | 検出（`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`、`cpu_records_initial_validation_planned_updates_and_tatara_export`） | 
 | GC05-B2 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::finish` | 診断だけは出力先の整数ネットに代えて学習チェックポイントを読む。 | [GC05-B2.patch](patches/GC05-B2.patch) | `crates/minase-trainer/tests/train_cli.rs::training_report_matches_selected_network_and_samples` | 多数の対局、幅16のSimple、診断の子プロセス | 検出（`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`、`cpu_records_initial_validation_planned_updates_and_tatara_export`） | 
 | GC05-B3 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::finish` | 最良が別epochなら、診断だけは最新の有効な整数ネットを使う。 | [GC05-B3.patch](patches/GC05-B3.patch) | `crates/minase-trainer/tests/train_cli.rs::training_report_matches_selected_network_and_samples` | 多数の対局、幅16のSimple、診断の子プロセス | 生存 | 
 | GC05-B4 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::advance` | 訓練済みの行に対応するlatest.npzを途中では確定せず、完了時だけ保存する。 | [GC05-B4.patch](patches/GC05-B4.patch) | `crates/minase-trainer/src/nnue/train/tests.rs::completed_superbatch_is_recoverable_before_finish` | 多数の対局、幅16のSimple、診断の子プロセス | 生存 | 

## GC06

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/diagnostics/nnue_moves.rs`：`terminal_moves_never_reach_the_static_evaluator`
- `crates/minase-trainer/tests/diagnostics.rs`：`removal_rejects_scale_mismatch_and_empty_removals_without_report`、`simple_moves_record_capture_of_last_king_without_static_evaluation`、`simple_removal_includes_prince_and_records_last_royal_removal`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/diagnostics/nnue_moves.rs`：`move_rows`、`run`
- `crates/minase-trainer/src/diagnostics/nnue_removal.rs`：`integer_removals`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC06-A1 | `crates/minase-trainer/src/diagnostics/nnue_moves.rs::move_rows` | 終局手を数えるが除外せず、静的評価へ進める。 | [GC06-A1.patch](patches/GC06-A1.patch) | `crates/minase-trainer/tests/diagnostics.rs::simple_moves_record_capture_of_last_king_without_static_evaluation` | 浮動小数checkpoint、幅16のネット | 検出（`diagnostics::nnue_moves::tests::terminal_moves_never_reach_the_static_evaluator`、`simple_moves_record_capture_of_last_king_without_static_evaluation`） | 
 | GC06-A2 | `crates/minase-trainer/src/diagnostics/nnue_removal.rs::integer_removals` | HalfKP_vmでも太子の除去を調べない。 | [GC06-A2.patch](patches/GC06-A2.patch) | `crates/minase-trainer/tests/diagnostics.rs::simple_removal_includes_prince_and_records_last_royal_removal` | 幅16のSimple、GPU、子プロセス | 検出（`simple_removal_includes_prince_and_records_last_royal_removal`） | 
 | GC06-B1 | `crates/minase-trainer/src/diagnostics/nnue_moves.rs::run` | 整数ネットの隣にある未使用の `best.npz` を必須にする。 | [GC06-B1.patch](patches/GC06-B1.patch) | `crates/minase-trainer/tests/diagnostics.rs::simple_moves_record_capture_of_last_king_without_static_evaluation` | 浮動小数checkpoint、幅16のネット | 生存 | 

## GC07

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/simple/tests.rs`：`cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/nnue/simple/bench.rs`：`SkipEstimate::sample`、`run`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC07-A1 | `crates/minase-trainer/src/nnue/simple/bench.rs::run` | 教師の尺度の比較を丸め済み出力除数だけにする。 | [GC07-A1.patch](patches/GC07-A1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::bench_settings_reject_different_teacher_scales_for_same_divisor` | 実学習、モデル、子プロセス | 検出（`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions`） | 
 | GC07-A2 | `crates/minase-trainer/src/nnue/simple/bench.rs::SkipEstimate::sample` | 勾配clearの率に前回でなく現在の使用行を使う。 | [GC07-A2.patch](patches/GC07-A2.patch) | `crates/minase-trainer/src/nnue/simple/bench/tests.rs::skip_fractions_distinguish_previous_present_and_cumulative_marks` | チェックポイント、実更新、GPU | 検出（`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions`） | 
 | GC07-B1 | `crates/minase-trainer/src/nnue/simple/bench.rs::run` | 幅照合の要求側にも保存幅を渡し、不一致を見逃す。 | [GC07-B1.patch](patches/GC07-B1.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::cpu_bench_rejects_checkpoint_for_another_width` | 幅16のモデル、実更新、GPU | 検出（`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions`） | 
 | GC07-B2 | `crates/minase-trainer/src/nnue/simple/bench.rs::run` | 保存済みモーメントを捨て、新しい最適化器で更新を始める。 | [GC07-B2.patch](patches/GC07-B2.patch) | `crates/minase-trainer/src/nnue/simple/tests.rs::cpu_bench_first_update_uses_restored_moments` | 幅16のモデル、GPU、子プロセス | 検出（`nnue::simple::tests::cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions`） | 

## GC08

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/tests/fm_train.rs`：`equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion`
- `crates/minase-trainer/tests/nn.rs`：`epoch_zero_ties_strict_improvements_and_patience_boundaries`
- `crates/minase-trainer/tests/pst_train.rs`：`epoch_zero_is_not_a_candidate_and_equal_losses_stop_at_patience`
- `crates/minase-trainer/tests/train_cli.rs`：`validation_exports_best_weights_even_when_training_moves_farther`、`validation_plateau_keeps_first_trained_checkpoint_across_resume`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/fm/train.rs`：`Session::finish`、`epoch_stop_reason`
- `crates/minase-trainer/src/nn/stopping.rs`：`patience_reached`、`update_best`
- `crates/minase-trainer/src/nnue/train/mod.rs`：`Session::finish`、`Session::stopping_condition`
- `crates/minase-trainer/src/nnue/train/record.rs`：`ValidationHistory::record`、`reconcile_log`
- `crates/minase-trainer/src/pst/train.rs`：`epoch_stop_reason`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC08-A1 | `crates/minase-trainer/src/nn/stopping.rs::update_best` | 未学習のepoch 0を最良候補に入れる。 | [GC08-A1.patch](patches/GC08-A1.patch) | `crates/minase-trainer/tests/nn.rs::epoch_zero_ties_strict_improvements_and_patience_boundaries` | 実学習、モデル、子プロセス | 検出（`epoch_zero_ties_strict_improvements_and_patience_boundaries`） | 
 | GC08-A2 | `crates/minase-trainer/src/nn/stopping.rs::patience_reached` | patienceと等しいときに終了せず、次のepochまで進める。 | [GC08-A2.patch](patches/GC08-A2.patch) | `crates/minase-trainer/tests/nn.rs::epoch_zero_ties_strict_improvements_and_patience_boundaries` | 実学習、モデル、子プロセス | 検出（`equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion`、`epoch_zero_ties_strict_improvements_and_patience_boundaries`、`epoch_zero_is_not_a_candidate_and_equal_losses_stop_at_patience`） | 
 | GC08-A3 | `crates/minase-trainer/src/nnue/train/record.rs::ValidationHistory::record` | NNUEで同率なら後の重みに最良を更新する。 | [GC08-A3.patch](patches/GC08-A3.patch) | `crates/minase-trainer/src/nnue/train/record/tests.rs::validation_history_excludes_initial_and_keeps_first_tie` | 実学習、モデル、子プロセス | 検出（`validation_plateau_keeps_first_trained_checkpoint_across_resume`） | 
 | GC08-A4 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::stopping_condition` | NNUEのpatience到達を1回遅らせる。 | [GC08-A4.patch](patches/GC08-A4.patch) | `crates/minase-trainer/src/nnue/train/tests.rs::validation_patience_stops_at_the_configured_count` | 実学習、モデル、子プロセス | 検出（`validation_plateau_keeps_first_trained_checkpoint_across_resume`） | 
 | GC08-B1 | `crates/minase-trainer/src/pst/train.rs::epoch_stop_reason` | 同じepochでpatienceと予算に達した場合に予算を優先する。 | [GC08-B1.patch](patches/GC08-B1.patch) | `crates/minase-trainer/src/pst/train/tests.rs::patience_takes_precedence_over_epoch_budget` | 実学習、モデル、子プロセス | 生存 | 
 | GC08-B2 | `crates/minase-trainer/src/fm/train.rs::epoch_stop_reason` | 同じepochでpatienceと予算に達した場合に予算を優先する。 | [GC08-B2.patch](patches/GC08-B2.patch) | `crates/minase-trainer/src/fm/train/tests.rs::patience_takes_precedence_over_epoch_budget` | 実学習、モデル、子プロセス | 生存 | 
 | GC08-B3 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::finish` | 最良が最新でなくても、保存済み最良の代わりに現在の重みを書き出す。 | [GC08-B3.patch](patches/GC08-B3.patch) | `crates/minase-trainer/tests/train_cli.rs::validation_exports_best_weights_even_when_training_moves_farther` | 多数の対局、GPU、幅16のSimple | 検出（`validation_exports_best_weights_even_when_training_moves_farther`） | 
 | GC08-B4 | `crates/minase-trainer/src/nnue/train/record.rs::reconcile_log` | 再開時の復元で初期損失だけを読み、学習済みの損失を反映しない。 | [GC08-B4.patch](patches/GC08-B4.patch) | `crates/minase-trainer/src/nnue/train/record/tests.rs::resume_reconciles_validation_history_at_committed_checkpoint` | 準備のための実学習、GPU、子プロセス | 検出（`validation_plateau_keeps_first_trained_checkpoint_across_resume`） | 
 | GC08-B5 | `crates/minase-trainer/src/fm/train.rs::Session::finish` | 量子化に成功すれば、補正0でも採用候補として報告する。 | [GC08-B5.patch](patches/GC08-B5.patch) | `crates/minase-trainer/tests/fm_train.rs::zero_correction_is_exported_but_excluded` | 多epochの学習、GPU | 検出（`equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion`） | 

## GC09

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/tests/fm_train.rs`：`continuous_and_resumed_training_match_weights_moments_losses_and_exports`、`five_zero_embedding_gradients_fail_and_preserve_their_record`
- `crates/minase-trainer/tests/joint_train.rs`：`five_zero_coefficient_gradients_fail_with_norms_preserved`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/fm/train.rs`：`Session::train_epoch`、`train`
- `crates/minase-trainer/src/joint/compute.rs`：`GradientNorm::new`
- `crates/minase-trainer/src/joint/train.rs`：`Session::train_epoch`、`train`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC09-A1 | `crates/minase-trainer/src/fm/train.rs::Session::train_epoch` | ゼロ勾配を5件目ではなく4件目で拒否する。 | [GC09-A1.patch](patches/GC09-A1.patch) | `crates/minase-trainer/src/fm/train/tests.rs::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 実学習、モデル、子プロセス | 検出（`five_zero_embedding_gradients_fail_and_preserve_their_record`） | 
 | GC09-A2 | `crates/minase-trainer/src/joint/train.rs::Session::train_epoch` | ゼロ勾配を5件目ではなく4件目で拒否する。 | [GC09-A2.patch](patches/GC09-A2.patch) | `crates/minase-trainer/src/joint/train/tests.rs::first_five_coefficient_gradients_distinguish_zero_and_nonzero` | 実学習、モデル、子プロセス | 検出（`five_zero_coefficient_gradients_fail_with_norms_preserved`） | 
 | GC09-B1 | `crates/minase-trainer/src/fm/train.rs::Session::train_epoch` | FMで埋め込みの代わりに係数aを判定する。 | [GC09-B1.patch](patches/GC09-B1.patch) | `crates/minase-trainer/src/fm/train/tests.rs::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 実学習、モデル、子プロセス | 検出（`five_zero_embedding_gradients_fail_and_preserve_their_record`） | 
 | GC09-B2 | `crates/minase-trainer/src/joint/train.rs::Session::train_epoch` | 同時学習で係数aの代わりに埋め込みを判定する。 | [GC09-B2.patch](patches/GC09-B2.patch) | `crates/minase-trainer/src/joint/train/tests.rs::first_five_coefficient_gradients_distinguish_zero_and_nonzero` | 実学習、モデル、子プロセス | 検出（`five_zero_coefficient_gradients_fail_with_norms_preserved`） | 
 | GC09-B3 | `crates/minase-trainer/src/fm/train.rs::Session::train_epoch` | 5件がすべてゼロではなく、どれか1件がゼロなら拒否する。 | [GC09-B3.patch](patches/GC09-B3.patch) | `crates/minase-trainer/src/fm/train/tests.rs::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 実学習、モデル、子プロセス | 検出（`continuous_and_resumed_training_match_weights_moments_losses_and_exports`） | 
 | GC09-B4 | `crates/minase-trainer/src/joint/train.rs::train` | 異常で拒否するときでも書き出し先を先に作ってしまう。 | [GC09-B4.patch](patches/GC09-B4.patch) | `crates/minase-trainer/tests/joint_train.rs::five_zero_coefficient_gradients_fail_with_norms_and_no_export` | 多数epochの学習、GPU、子プロセス | 生存 | 
 | GC09-B5 | `crates/minase-trainer/src/fm/train.rs::train` | 失敗のsummaryを保存するときに観測したノルムを空にする。 | [GC09-B5.patch](patches/GC09-B5.patch) | `crates/minase-trainer/tests/fm_train.rs::five_zero_embedding_gradients_fail_and_preserve_their_record` | 多数epochの学習、GPU、子プロセス | 検出（`five_zero_embedding_gradients_fail_and_preserve_their_record`） | 
 | GC09-B6 | `crates/minase-trainer/src/joint/compute.rs::GradientNorm::new` | 記録用の係数aに埋め込みのノルムを入れる。 | [GC09-B6.patch](patches/GC09-B6.patch) | `crates/minase-trainer/tests/joint_train.rs::five_zero_coefficient_gradients_fail_with_norms_and_no_export` | 多数epochの学習、GPU、子プロセス | 検出（`five_zero_coefficient_gradients_fail_with_norms_preserved`） | 

## GC11

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/tests/calibration.rs`：`resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing`
- `crates/minase-trainer/tests/fm_train.rs`：`resume_rejects_trajectory_changes_and_input_changes_before_writing`
- `crates/minase-trainer/tests/joint_train.rs`：`resume_rejects_trajectory_changes_before_writing`
- `crates/minase-trainer/tests/pst_train.rs`：`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run`
- `crates/minase-trainer/tests/spill.rs`：`resume_rejects_a_changed_bucket_count`
- `crates/minase-trainer/tests/train_cli.rs`：`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts`、`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/data/calibration.rs`：`TeacherCpPerLogitSource::resolve_estimates`
- `crates/minase-trainer/src/fm/record.rs`：`configuration`
- `crates/minase-trainer/src/fm/train.rs`：`Session::new`
- `crates/minase-trainer/src/joint/record.rs`：`configuration`
- `crates/minase-trainer/src/joint/train.rs`：`Session::new`
- `crates/minase-trainer/src/nn/checkpoint.rs`：`Configuration::check`、`Configuration::from_document`
- `crates/minase-trainer/src/nnue/train/mod.rs`：`Session::new`
- `crates/minase-trainer/src/nnue/train/record.rs`：`configuration`
- `crates/minase-trainer/src/pst/record.rs`：`configuration`
- `crates/minase-trainer/src/pst/train.rs`：`Session::new`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC11-A1 | `crates/minase-trainer/src/nn/checkpoint.rs::Configuration::check` | seedの差を固有の原因ではなく一般のSettingsへ分類する。 | [GC11-A1.patch](patches/GC11-A1.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::configuration_classifies_field_mismatches` | 実学習、モデル、子プロセス | 検出（`resume_rejects_trajectory_changes_and_input_changes_before_writing`、`resume_rejects_trajectory_changes_before_writing`、`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run`、`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts`） | 
 | GC11-A2 | `crates/minase-trainer/src/nn/checkpoint.rs::Configuration::check` | 文書全体の比較から前処理の欄を外す。 | [GC11-A2.patch](patches/GC11-A2.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::configuration_classifies_field_mismatches` | 実学習、モデル、子プロセス | 検出（`resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing`、`resume_rejects_trajectory_changes_and_input_changes_before_writing`、`resume_rejects_trajectory_changes_before_writing`、`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run`、`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts`） | 
 | GC11-A3 | `crates/minase-trainer/src/nnue/train/record.rs::configuration` | NNUEの軌跡を決めるbucket数を設定に含めない。 | [GC11-A3.patch](patches/GC11-A3.patch) | `crates/minase-trainer/src/nnue/train/record/tests.rs::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 実学習、モデル、子プロセス | 検出（`resume_rejects_a_changed_bucket_count`） | 
 | GC11-A4 | `crates/minase-trainer/src/data/calibration.rs::TeacherCpPerLogitSource::resolve_estimates` | 校正ファイルの同一性から文書の内容を落とす。 | [GC11-A4.patch](patches/GC11-A4.patch) | `crates/minase-trainer/tests/calibration.rs::resume_rejects_changes_to_calibration_path_or_document` | 準備のための実学習、GPU、子プロセス | 検出（`resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing`） | 
 | GC11-B1 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::new` | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | [GC11-B1.patch](patches/GC11-B1.patch) | `crates/minase-trainer/tests/train_cli.rs::nnue_resume_rejection_preserves_all_artifact_bytes` | 準備のための実学習、GPU、子プロセス | 検出（`resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts`、`resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts`） | 
 | GC11-B2 | `crates/minase-trainer/src/pst/train.rs::Session::new` | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | [GC11-B2.patch](patches/GC11-B2.patch) | `crates/minase-trainer/tests/pst_train.rs::pst_resume_rejection_preserves_all_artifact_bytes` | 準備のための実学習、GPU、子プロセス | 検出（`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run`） | 
 | GC11-B3 | `crates/minase-trainer/src/fm/train.rs::Session::new` | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | [GC11-B3.patch](patches/GC11-B3.patch) | `crates/minase-trainer/tests/fm_train.rs::fm_resume_rejection_preserves_all_artifact_bytes` | 準備のための実学習、GPU、子プロセス | 検出（`resume_rejects_trajectory_changes_and_input_changes_before_writing`） | 
 | GC11-B4 | `crates/minase-trainer/src/joint/train.rs::Session::new` | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | [GC11-B4.patch](patches/GC11-B4.patch) | `crates/minase-trainer/tests/joint_train.rs::joint_resume_rejection_preserves_all_artifact_bytes` | 準備のための実学習、GPU、子プロセス | 検出（`resume_rejects_trajectory_changes_before_writing`） | 
 | GC11-B5 | `crates/minase-trainer/src/pst/record.rs::configuration` | pstの保存設定から軌跡を決める`batch`のトップレベル欄を落とす。 | [GC11-B5.patch](patches/GC11-B5.patch) | `crates/minase-trainer/src/pst/record/tests.rs::pst_resume_configuration_keeps_all_trajectory_fields` | 実学習、モデル、子プロセス | 検出（`resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run`） | 
 | GC11-B6 | `crates/minase-trainer/src/fm/record.rs::configuration` | fmの保存設定から軌跡を決める`batch`のトップレベル欄を落とす。 | [GC11-B6.patch](patches/GC11-B6.patch) | `crates/minase-trainer/src/fm/record/tests.rs::fm_resume_configuration_keeps_all_trajectory_fields` | 実学習、モデル、子プロセス | 検出（`resume_rejects_trajectory_changes_and_input_changes_before_writing`） | 
 | GC11-B7 | `crates/minase-trainer/src/joint/record.rs::configuration` | jointの保存設定から軌跡を決める`pst_lr`のトップレベル欄を落とす。 | [GC11-B7.patch](patches/GC11-B7.patch) | `crates/minase-trainer/src/joint/record/tests.rs::joint_resume_configuration_keeps_all_trajectory_fields` | 実学習、モデル、子プロセス | 検出（`resume_rejects_trajectory_changes_before_writing`） | 
 | GC11-B8 | `crates/minase-trainer/src/nn/checkpoint.rs::Configuration::from_document` | 前処理欄が存在しない原因をinputs欠落として報告する。 | [GC11-B8.patch](patches/GC11-B8.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::configuration_reports_which_required_field_is_missing` | 実学習、モデル、子プロセス | 生存 | 

## GC12

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/tests/calibration.rs`：`all_six_class_attributes_are_required_to_match`、`invalid_calibrations_fail_before_training_and_keep_typed_causes`、`reordered_inputs_match_by_attributes_and_allow_zero_lambda_without_entries`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/data/calibration.rs`：`TeacherCpPerLogitSource::resolve_estimates`、`match_calibration`
- `crates/minase-trainer/src/pst/train.rs`：`Session::new`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC12-A1 | `crates/minase-trainer/src/data/calibration.rs::match_calibration` | 尺度0を正として受理する。 | [GC12-A1.patch](patches/GC12-A1.patch) | `crates/minase-trainer/src/data/calibration/tests.rs::calibration_rejects_invalid_scale_with_entry_number` | 準備のための実学習、GPU、子プロセス | 検出（`invalid_calibrations_fail_before_training_and_keep_typed_causes`） | 
 | GC12-A2 | `crates/minase-trainer/src/data/calibration.rs::match_calibration` | 重複を余分な分類として報告する。 | [GC12-A2.patch](patches/GC12-A2.patch) | `crates/minase-trainer/src/data/calibration/tests.rs::calibration_distinguishes_duplicate_missing_and_unexpected_classes` | 準備のための実学習、GPU、子プロセス | 検出（`invalid_calibrations_fail_before_training_and_keep_typed_causes`） | 
 | GC12-A3 | `crates/minase-trainer/src/data/calibration.rs::match_calibration` | 教師分類の照合で探索予算を無視する。 | [GC12-A3.patch](patches/GC12-A3.patch) | `crates/minase-trainer/src/data/calibration/tests.rs::calibration_matches_all_six_teacher_class_attributes` | 準備のための実学習、GPU、子プロセス | 検出（`all_six_class_attributes_are_required_to_match`、`invalid_calibrations_fail_before_training_and_keep_typed_causes`） | 
 | GC12-A4 | `crates/minase-trainer/src/data/calibration.rs::TeacherCpPerLogitSource::resolve_estimates` | raw JSONの構文エラーをファイル形式識別子の不一致へ置き換える。 | [GC12-A4.patch](patches/GC12-A4.patch) | `crates/minase-trainer/src/data/calibration/tests.rs::calibration_preserves_raw_json_decode_error` | 準備のための実学習、GPU、子プロセス | 検出（`invalid_calibrations_fail_before_training_and_keep_typed_causes`） | 
 | GC12-B1 | `crates/minase-trainer/src/pst/train.rs::Session::new` | 校正エラーをPSTで包み直し、元の分類を失う。 | [GC12-B1.patch](patches/GC12-B1.patch) | `crates/minase-trainer/tests/calibration.rs::pst_calibration_failure_keeps_cause_without_creating_output` | 準備のための実学習、GPU、子プロセス | 検出（`invalid_calibrations_fail_before_training_and_keep_typed_causes`、`all_six_class_attributes_are_required_to_match`） | 
 | GC12-B2 | `crates/minase-trainer/src/pst/train.rs::Session::new` | 校正を検査する前に新規の出力先を作る。 | [GC12-B2.patch](patches/GC12-B2.patch) | `crates/minase-trainer/tests/calibration.rs::pst_calibration_failure_keeps_cause_without_creating_output` | 準備のための実学習、GPU、子プロセス | 検出（`all_six_class_attributes_are_required_to_match`、`invalid_calibrations_fail_before_training_and_keep_typed_causes`） | 

## GC13

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/tests/train_cli.rs`：`rules_are_parsed_and_checked_for_every_teacher`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/nnue/train/mod.rs`：`Session::new`
- `crates/minase-trainer/src/nnue/train/record.rs`：`configuration`
- `crates/minase-trainer/src/nnue/train/store.rs`：`Store::check_rules`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC13-A1 | `crates/minase-trainer/src/nnue/train/store.rs::Store::check_rules` | 2つ目以降の入力のヘッダを検査しない。 | [GC13-A1.patch](patches/GC13-A1.patch) | `crates/minase-trainer/src/nnue/train/store/tests.rs::rules_are_checked_for_every_teacher_including_the_second` | 多数の教師レコード、学習、子プロセス | 検出（`rules_are_parsed_and_checked_for_every_teacher`） | 
 | GC13-B1 | `crates/minase-trainer/src/nnue/train/record.rs::configuration` | 正規化した規則コードでなく入力された別名をsettingsへ保存する。 | [GC13-B1.patch](patches/GC13-B1.patch) | `crates/minase-trainer/src/nnue/train/record/tests.rs::resume_configuration_normalizes_named_and_coded_rules` | 多数の教師レコード、学習、子プロセス | 検出（`rules_are_parsed_and_checked_for_every_teacher`） | 
 | GC13-B2 | `crates/minase-trainer/src/nnue/train/mod.rs::Session::new` | 学習入口が明示の規則でなくJCSAをstoreへ渡す。 | [GC13-B2.patch](patches/GC13-B2.patch) | `crates/minase-trainer/tests/train_cli.rs::training_checks_teachers_against_explicit_nondefault_rules` | 多数の教師レコード、GPU、子プロセス | 検出（`rules_are_parsed_and_checked_for_every_teacher`） | 

## GC28

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nn/checkpoint.rs`：`checkpoint_reader_rejects_zip_corruption_with_the_existing_errors`
- `crates/minase-trainer/tests/fm_train.rs`：`checkpoint_rejects_corruption_and_output_directory_must_be_empty`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/fm/train.rs`：`Session::new`
- `crates/minase-trainer/src/nn/checkpoint.rs`：`Reader::with_metadata`
- `crates/minase-trainer/src/nn/npz.rs`：`decode_members`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC28-A1 | `crates/minase-trainer/src/nn/npz.rs::decode_members` | ZIPのメンバー本文をCRC32と照合しない。 | [GC28-A1.patch](patches/GC28-A1.patch) | `crates/minase-trainer/tests/fm_train.rs::fm_checkpoint_rejects_crc_corruption_and_another_model_kind` | 準備のための実学習、GPU、子プロセス | 検出（`nn::checkpoint::tests::checkpoint_reader_rejects_zip_corruption_with_the_existing_errors`、`checkpoint_rejects_corruption_and_output_directory_must_be_empty`） | 
 | GC28-A2 | `crates/minase-trainer/src/fm/train.rs::Session::new` | 空であっても作成済みの出力ディレクトリを拒否する。 | [GC28-A2.patch](patches/GC28-A2.patch) | `crates/minase-trainer/tests/fm_train.rs::fm_training_accepts_existing_empty_output_directory` | 準備のための学習、GPU | 検出（`checkpoint_rejects_corruption_and_output_directory_must_be_empty`） | 
 | GC28-B1 | `crates/minase-trainer/src/fm/train.rs::Session::new` | 新規出力先の拒否を非空から最新チェックポイントがある場合だけへ狭める。 | [GC28-B1.patch](patches/GC28-B1.patch) | `crates/minase-trainer/tests/fm_train.rs::nonempty_output_without_checkpoint_is_rejected_and_untouched` | 準備のための実学習、GPU、子プロセス | 生存 | 
 | GC28-B2 | `crates/minase-trainer/src/fm/train.rs::Session::new` | 非空の出力先の拒否を返す直前に構成を書き換える。 | [GC28-B2.patch](patches/GC28-B2.patch) | `crates/minase-trainer/tests/fm_train.rs::nonempty_output_without_checkpoint_is_rejected_and_untouched` | 準備のための実学習、GPU、子プロセス | 検出（`checkpoint_rejects_corruption_and_output_directory_must_be_empty`） | 
 | GC28-B3 | `crates/minase-trainer/src/nn/checkpoint.rs::Reader::with_metadata` | チェックポイントのモデル種別の照合を省く。 | [GC28-B3.patch](patches/GC28-B3.patch) | `crates/minase-trainer/src/nn/checkpoint/tests.rs::checkpoint_rejects_mismatched_model_kind_before_arrays` | 準備のための実学習、GPU、子プロセス | 生存 | 

## GC29

対象のテストと同じ判断を確かめた追加テスト：
- `crates/minase-trainer/src/nnue/layerstack/tests.rs`：`scales_validate_teacher_and_rounded_divisor`
- `crates/minase-trainer/tests/train_cli.rs`：`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input`

判断のある段と、配線を確認した段：
- `crates/minase-trainer/src/main.rs`：`main`
- `crates/minase-trainer/src/nnue/layerstack/commands.rs`：`CheckArgs::teacher_cp_per_logit`
- `crates/minase-trainer/src/nnue/layerstack/model.rs`：`Scale::new`
- `crates/minase-trainer/src/nnue/train/args.rs`：`Args::teacher_cp_per_logit`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
 | GC29-A1 | `crates/minase-trainer/src/nnue/layerstack/model.rs::Scale::new` | 教師尺度0を教師尺度エラーにせず、出力除数のエラーへ進める。 | [GC29-A1.patch](patches/GC29-A1.patch) | `crates/minase-trainer/src/nnue/layerstack/tests.rs::scales_validate_teacher_and_rounded_divisor` | 子プロセス、教師データ、ネット | 検出（`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor`、`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input`） | 
 | GC29-A2 | `crates/minase-trainer/src/nnue/layerstack/model.rs::Scale::new` | 丸めた除数の上限にi32の最大値を含めない。 | [GC29-A2.patch](patches/GC29-A2.patch) | `crates/minase-trainer/src/nnue/layerstack/tests.rs::scales_validate_teacher_and_rounded_divisor` | 子プロセス、教師データ、ネット | 検出（`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor`） | 
 | GC29-B1 | `crates/minase-trainer/src/nnue/train/args.rs::Args::teacher_cp_per_logit` | 学習コマンドで尺度の指定を省略できるようにする。 | [GC29-B1.patch](patches/GC29-B1.patch) | `crates/minase-trainer/src/main/tests.rs::layerstack_commands_parse_required_teacher_scale_in_process` | 子プロセス、教師データ、ネット | 生存 | 
 | GC29-B2 | `crates/minase-trainer/src/nnue/layerstack/commands.rs::CheckArgs::teacher_cp_per_logit` | check-equivalenceとbench-stepの尺度引数を誤った長い名前で登録する。 | [GC29-B2.patch](patches/GC29-B2.patch) | `crates/minase-trainer/src/main/tests.rs::layerstack_commands_parse_required_teacher_scale_in_process` | 子プロセス、教師データ、ネット | 検出（`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input`） | 
 | GC29-B3 | `crates/minase-trainer/src/main.rs::main` | 値域エラーの原因を表示するが終了コードを成功にする。 | [GC29-B3.patch](patches/GC29-B3.patch) | `crates/minase-trainer/tests/train_cli.rs::invalid_teacher_scale_exits_before_reading_input` | 実教師ファイル、ネット、GPU | 検出（`layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input`） | 
