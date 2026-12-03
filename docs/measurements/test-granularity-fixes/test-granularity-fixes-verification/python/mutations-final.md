# zeroと同梱のPythonのテストの変異検査

対象はコミット `6fc879561133aad616128ef226afe5749b2b34a8` のGC16〜GC23とZ1〜Z9である。

## 実行コマンド

以下をリポジトリの根で実行する。zeroの導入済み環境は同期せずに使い、GPUは隠す。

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
nice -n 10 "$UV_PROJECT_ENVIRONMENT/bin/python" -B "$out/run-final-mutations.py"
```

zeroは仮想環境のPython、GC22・GC23とZ9はシステムのPythonを使い、いずれも `nice -n 10` の下で `python -B -m unittest -v <完全名>` を実行した。
変異を入れない同じ担当テストが通り、変異だけを入れたときにその担当テストが失敗したものを「検出」とした。
変異はソースの写しに1件ずつ適用し、実行後に逆適用して差分がないことを確認した。
コンパイルの失敗、実行できないテスト、テスト名の不一致は検出に数えない。

## 組ごとの結果

| 組 | 検出 | 生存 | 差分確認で判定 | 適用不可 | 全件 |
|---|---:|---:|---:|---:|---:|
| A | 34 | 0 | 0 | 0 | 34 |
| B | 61 | 0 | 0 | 0 | 61 |
| 追加の組B | 18 | 0 | 0 | 0 | 18 |
| 合計 | 113 | 0 | 0 | 0 | 113 |

未変異で通過した担当テストは78件、作り直したパッチは5件である。
再生成した差分は`Z1-B1`、`Z1-B2`、`Z1-B3`、`Z1-B4`、`Z1-B5`。割り当ての関数の文書文字列を含む文脈を更新し、各変異の置き換えは保った。

## 変異と担当テスト

| 番号とパッチ | 組 | 置き換え | 担当テストの完全名 | 結果 |
|---|---|---|---|---|
| [GC16-A1](patches/GC16-A1.patch) | A | 40文字のコミットを16進数字でなく英数字として受理する。 | `tests.test_train.TrainValidationTests.test_invalid_commit_is_rejected_before_output` | 検出 |
| [GC16-A2](patches/GC16-A2.patch) | A | CPUで要求されたbf16を拒否しない。 | `tests.test_train.TrainValidationTests.test_cpu_bf16_is_rejected` | 検出 |
| [GC16-A3](patches/GC16-A3.patch) | A | summaryがある完了済みの出力先でも再開を試みる。 | `tests.test_train.TrainValidationTests.test_summary_marks_a_finished_run` | 検出 |
| [GC16-A4](patches/GC16-A4.patch) | A | 未完チェックポイントを次サイクルの初期値として許す。 | `tests.test_train.TrainValidationTests.test_unfinished_training_cannot_initialize_the_next_cycle` | 検出 |
| [GC16-A5](patches/GC16-A5.patch) | A | 空でない出力先の検査を飛ばす。 | `tests.test_train.TrainValidationTests.test_nonempty_training_output_is_preserved` | 検出 |
| [GC16-B3](patches/GC16-B3.patch) | B | 全体の診断標本が空でも、最新の診断標本だけが空の場合と同じ原因を報告する。 | `tests.test_train.TrainValidationTests.test_empty_training_diagnostic_sample_is_rejected_before_updates` | 検出 |
| [GC16-B1](patches/GC16-B1.patch) | B | 診断を正しく出すが、失敗をOSに終了コード2として返す。 | `tests.test_train.TrainValidationTests.test_training_cli_reports_one_error_line_and_exits_one` | 検出 |
| [GC16-B2](patches/GC16-B2.patch) | B | 存在しない初期チェックポイントの拒否より先に出力先を作る。 | `tests.test_train.TrainValidationTests.test_missing_checkpoint_does_not_create_output` | 検出 |
| [GC17-A1](patches/GC17-A1.patch) | A | 生のパス文字列ではなく正規化したパスで比較する。 | `tests.test_train.ResumeTests.test_resume_compares_original_path_strings` | 検出 |
| [GC17-A2](patches/GC17-A2.patch) | A | ファイルのサイズだけを照合し、訓練数と検証数を無視する。 | `tests.test_train.ResumeTests.test_resume_checks_each_file_size_and_position_counts` | 検出 |
| [GC17-A3](patches/GC17-A3.patch) | A | 保存config側だけの不一致を見逃す。 | `tests.test_train.ResumeTests.test_resume_checks_both_saved_sampling_records` | 検出 |
| [GC17-B1](patches/GC17-B1.patch) | B | 保存state側だけの不一致を見逃す。 | `tests.test_train.ResumeTests.test_resume_checks_both_saved_sampling_records` | 検出 |
| [GC17-B2](patches/GC17-B2.patch) | B | 元のMNSDを読むが、保存済みのサンプリングの照合を呼ばない。 | `tests.test_train.ResumeTests.test_resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint` | 検出 |
| [GC17-B3](patches/GC17-B3.patch) | B | 抽出順を捨て、昇順に並べた添字をハッシュする。 | `tests.test_train.TrainingRecordsTests.test_sampling_digest_preserves_seed_and_selection_order` | 検出 |
| [GC18-A1](patches/GC18-A1.patch) | A | 標本の下限1を誤って拒否する。 | `tests.test_cli.SamplesArgumentTests.test_samples_parses_latest_and_positive_integers` | 検出 |
| [GC18-A2](patches/GC18-A2.patch) | A | 末尾のパスの順を無視する。 | `tests.test_replay_buffer.ReplayBufferTests.test_latest_paths_must_match_the_suffix_as_strings_in_order` | 検出 |
| [GC18-A3](patches/GC18-A3.patch) | A | 全標本数と等しい要求まで過大と判定する。 | `tests.test_replay_buffer.ReplayBufferTests.test_sample_count_includes_exact_replay_size` | 検出 |
| [GC18-A4](patches/GC18-A4.patch) | A | ちょうど1バッチの標本も不足として拒否する。 | `tests.test_replay_buffer.ReplayBufferTests.test_latest_size_equal_to_batch_size_makes_one_full_update` | 検出 |
| [GC18-A5](patches/GC18-A5.patch) | A | バッチとミクロバッチの整除性の検査を外す。 | `tests.test_fabric.FabricArgumentTests.test_batch_is_divisible_by_microbatch_before_loading` | 検出 |
| [GC18-B1](patches/GC18-B1.patch) | B | ミクロバッチ数ではなくbatch_sizeの対ランク整除性を検査する。 | `tests.test_fabric.FabricArgumentTests.test_microbatch_count_is_divisible_by_world_size` | 検出 |
| [GC18-B2](patches/GC18-B2.patch) | B | ミクロバッチ数ではなく指定標本数の対ランク整除性を検査し、latestなら飛ばす。 | `tests.test_fabric.FabricArgumentTests.test_microbatch_count_is_divisible_by_world_size` | 検出 |
| [GC18-B3](patches/GC18-B3.patch) | B | 新規学習の初期検査に実際のランク数の代わりに1を渡す。 | `tests.test_fabric.FabricTests.test_two_rank_cli_rejects_indivisible_microbatch_count_before_loading` | 検出 |
| [GC18-B4](patches/GC18-B4.patch) | B | 解析した標本数を捨ててlatestで読む。 | `tests.test_train.TrainingCycleTests.test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen` | 検出 |
| [GC19-A1](patches/GC19-A1.patch) | A | ウォームアップの初回を0にずらす。 | `tests.test_lr_schedule.LearningRateBoundaryTests.test_learning_rate_before_at_and_after_warmup` | 検出 |
| [GC19-A2](patches/GC19-A2.patch) | A | ウォームアップ後も学習率を線形に増やす。 | `tests.test_lr_schedule.LearningRateBoundaryTests.test_learning_rate_before_at_and_after_warmup` | 検出 |
| [GC19-B1](patches/GC19-B1.patch) | B | 最初の最適化器グループだけに学習率を設定する。 | `tests.test_lr_schedule.LearningRateUpdateTests.test_each_optimizer_group_has_scheduled_lr_at_step` | 検出 |
| [GC19-B2](patches/GC19-B2.patch) | B | 現在の更新が終わった後に学習率を反映する。 | `tests.test_lr_schedule.LearningRateUpdateTests.test_each_optimizer_group_has_scheduled_lr_at_step` | 検出 |
| [GC19-B3](patches/GC19-B3.patch) | B | 次サイクルで累計更新数を0に戻して学習率の予定を引き継がない。 | `tests.test_lr_schedule.LearningRateUpdateTests.test_next_cycle_uses_saved_optimizer_step_at_warmup_boundary` | 検出 |
| [GC20-A1](patches/GC20-A1.patch) | A | 外部評価の必須3引数を省略できるようにする。 | `tests.test_external.ExternalArgumentTests.test_external_eval_requires_its_arguments` | 検出 |
| [GC20-A2](patches/GC20-A2.patch) | A | ONNX書き出しの必須2引数を省略可能にする。 | `tests.test_export.ExportArgumentTests.test_export_checkpoint_and_output_are_required` | 検出 |
| [GC20-A3](patches/GC20-A3.patch) | A | 新規学習と再開のreplay-threadsを省略可能にする。 | `tests.test_fabric.FabricArgumentTests.test_new_and_resumed_training_require_replay_threads` | 検出 |
| [GC20-A4](patches/GC20-A4.patch) | A | 新規学習のmicro-batch-sizeに既定値を与える。 | `tests.test_fabric.FabricArgumentTests.test_new_training_requires_microbatch_size` | 検出 |
| [GC20-B1](patches/GC20-B1.patch) | B | 既存の不正値の表にないcpu:0を構文上の装置の選択肢へ足す。 | `tests.test_external.ExternalArgumentTests.test_external_eval_accepts_only_cpu_and_cuda_device_names` | 検出 |
| [GC20-B2](patches/GC20-B2.patch) | B | 構文で受理したcudaを実行時にcpuへ差し替える。 | `tests.test_external.ExternalArgumentTests.test_external_eval_reports_cuda_unavailable_after_parsing` | 検出 |
| [GC21-A1](patches/GC21-A1.patch) | A | 丸めの保存と決定的なコンパイルを無効にする。 | `tests.test_compile.CompilationSettingsTests.test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward` | 検出 |
| [GC21-A2](patches/GC21-A2.patch) | A | 更新済みの元のネットでなく、コンパイル済みラッパーのキーを保存する。 | `tests.test_compile.CompileTests.test_checkpoint_uses_original_keys_and_updated_weights_after_multiple_updates` | 検出 |
| [GC21-B1](patches/GC21-B1.patch) | B | 最終診断の順伝播だけを追加でコンパイルし、診断専用グラフを作る。 | `tests.test_compile.CompileTests.test_two_updates_and_all_diagnostics_share_the_compilation_budget` | 検出 |
| [GC21-B2](patches/GC21-B2.patch) | B | 最新ファイルの診断用集合へ過去サイクルの標本も混ぜる。 | `tests.test_compile.CompileTests.test_final_diagnostics_distinguish_latest_from_replay_history` | 検出 |
| [GC22-A1](patches/GC22-A1.patch) | A | 概要の真偽値を整数として受理する。 | `test_measure_generation.MeasurementTests.test_report_rejects_non_integer_summary_counts` | 検出 |
| [GC22-A2](patches/GC22-A2.patch) | A | 標準出力の重複欄をエラーにせず後の値を採る。 | `test_measure_generation.MeasurementTests.test_report_rejects_duplicate_stdout_fields` | 検出 |
| [GC22-A3](patches/GC22-A3.patch) | A | 経過秒の0を拒否せず、1秒に置き換えて集計する。 | `test_measure_generation.MeasurementTests.test_report_requires_strictly_positive_elapsed_seconds` | 検出 |
| [GC22-A4](patches/GC22-A4.patch) | A | 出力の検査和の16進の検証を省く。 | `test_measure_generation.MeasurementTests.test_report_requires_a_sha256_checksum` | 検出 |
| [GC22-A5](patches/GC22-A5.patch) | A | 報告が完全でも非ゼロ終了を記録せず中止する。 | `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_records_generator_argv_in_odd_round_order` | 検出 |
| [GC22-B1](patches/GC22-B1.patch) | B | stderrをstdoutへ合流させ、診断行を報告の入力にする。 | `test_measure_generation.MeasurementTests.test_incomplete_nonzero_exit_preserves_game_files` | 検出 |
| [GC22-B2](patches/GC22-B2.patch) | B | 非ゼロ終了かつ報告が不完全でも棋譜を削除する。 | `test_measure_generation.MeasurementTests.test_incomplete_nonzero_exit_preserves_game_files` | 検出 |
| [GC22-B3](patches/GC22-B3.patch) | B | 奇数周だけ発行するシードを1増やすが、記録の周と順序は変えない。 | `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_records_generator_argv_in_odd_round_order` | 検出 |
| [GC23-A1](patches/GC23-A1.patch) | A | 絶対の周番号でなく今回の先頭からの相対偶奇で順序を決める。 | `test_measure_generation.MeasurementTests.test_round_parity_uses_absolute_round_numbers` | 検出 |
| [GC23-A2](patches/GC23-A2.patch) | A | 既存行のキーとの照合を飛ばし、出力先だけを検査する。 | `test_measure_generation.MeasurementTests.test_duplicate_run_is_rejected_from_existing_records` | 検出 |
| [GC23-B1](patches/GC23-B1.patch) | B | 最初の周の重複だけ確認し、後続の周の重複を見逃す。 | `test_measure_generation.MeasurementTests.test_duplicate_in_later_round_prevents_all_generation` | 検出 |
| [GC23-B2](patches/GC23-B2.patch) | B | 奇数周で発行順は反転するが、記録の順番欄は元の定義順を使う。 | `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_records_generator_argv_in_odd_round_order` | 検出 |
| [Z1-A1](patches/Z1-A1.patch) | A | 0以外のランクにも最新の検証行を保持させる。 | `tests.test_replay_buffer.ReplayBufferTests.test_ranks_keep_assigned_occurrences_and_rank_zero_diagnostics_without_the_tail` | 検出 |
| [Z1-B1](patches/Z1-B1.patch) | B | 要求されたランクを無視して常にランク0を割り当てる。 | `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 検出 |
| [Z1-B2](patches/Z1-B2.patch) | B | 2ランクのときランク0とランク1の所属を丸ごと交換する。 | `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 検出 |
| [Z1-B3](patches/Z1-B3.patch) | B | 隣の担当マイクロバッチへ進むときの歩幅を1増やす。 | `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 検出 |
| [Z1-B4](patches/Z1-B4.patch) | B | 各マイクロバッチ内の順序を逆にする。 | `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 検出 |
| [Z1-B5](patches/Z1-B5.patch) | B | 端数を切らず、先頭から補って次の更新に入れる。 | `tests.test_batch_assignment.RankAssignmentTests.test_microbatch_membership_and_order_follow_rank_for_every_update` | 検出 |
| [Z1-B6](patches/Z1-B6.patch) | B | 割り当ては正しくても毎回最初の更新の行の列を渡す。 | `tests.test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows` | 検出 |
| [Z1-B7](patches/Z1-B7.patch) | B | 途中から再開したとき最初に行うべき更新を1回飛ばす。 | `tests.test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows` | 検出 |
| [Z1-B8](patches/Z1-B8.patch) | B | 割り当ての通し番号を保持したデータの行へ変換しない。 | `tests.test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows` | 検出 |
| [Z1-B9](patches/Z1-B9.patch) | B | 平均する損失の係数の分子からランク数を落とす。 | `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` | 検出 |
| [Z1-B10](patches/Z1-B10.patch) | B | ランク1の逆伝播を0倍して勾配に寄与させない。 | `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` | 検出 |
| [Z1-B11](patches/Z1-B11.patch) | B | 全ランク共通の損失の係数を2倍する。 | `tests.test_accumulation.AccumulationTests.test_gradients_are_the_mean_and_statistics_update_for_every_microbatch` | 検出 |
| [Z1-B12](patches/Z1-B12.patch) | B | 最後以外の逆伝播でもランク間で勾配を同期する。 | `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size` | 検出 |
| [Z1-B13](patches/Z1-B13.patch) | B | 共通の上限ではなくランク1で2倍の上限を使う。 | `tests.test_fabric.FabricTests.test_both_ranks_clip_the_synchronized_gradient_to_the_same_limit` | 検出 |
| [Z1-B14](patches/Z1-B14.patch) | B | 2回目以降の更新では保存してきたモーメンタムを捨てる。 | `tests.test_batch_assignment.TrainingAssignmentTests.test_momentum_and_loss_averages_include_each_update_across_saves` | 検出 |
| [Z1-B15](patches/Z1-B15.patch) | B | 保存区間の損失の和を直前の更新の値で上書きする。 | `tests.test_batch_assignment.TrainingAssignmentTests.test_momentum_and_loss_averages_include_each_update_across_saves` | 検出 |
| [Z2-A1](patches/Z2-A1.patch) | A | 保存間隔に届かない最後の区間を保存しない。 | `tests.test_compile.CompileTests.test_two_updates_and_all_diagnostics_share_the_compilation_budget` | 検出 |
| [Z2-B1](patches/Z2-B1.patch) | B | 端数にある局面も実際に訓練した局面数に数える。 | `tests.test_train.TrainingRecordsTests.test_counts_exclude_the_tail_and_old_validation` | 検出 |
| [Z2-B2](patches/Z2-B2.patch) | B | 順序のハッシュで更新内の抽出順を捨てて通し番号をソートする。 | `tests.test_train.TrainingRecordsTests.test_data_order_digest_preserves_each_global_batch_in_order` | 検出 |
| [Z2-B3](patches/Z2-B3.patch) | B | 最新の診断で最新ファイルの代わりに過去のファイルを選ぶ。 | `tests.test_train.TrainingRecordsTests.test_final_diagnostic_sets_use_the_selected_game_occurrences` | 検出 |
| [Z2-B4](patches/Z2-B4.patch) | B | 引数のパスではなく正規化済みのパスを保存する。 | `tests.test_train.TrainingRecordsTests.test_file_provenance_preserves_argument_path_and_source_metadata` | 検出 |
| [Z2-B5](patches/Z2-B5.patch) | B | CPUの実行環境には機種名でなく装置の種類だけを記録する。 | `tests.test_train.TrainingRecordsTests.test_cpu_environment_records_the_actual_versions_and_machine` | 検出 |
| [Z2-B6](patches/Z2-B6.patch) | B | 保存するファイルごとの抽出前の件数の順序を反転する。 | `tests.test_train.TrainingRecordsTests.test_sampling_digest_preserves_seed_and_selection_order` | 検出 |
| [Z3-B1](patches/Z3-B1.patch) | B | 保存済みのパス列を使わず、再開時にもデータ一覧を読み直す。 | `tests.test_train.ResumeTests.test_resume_reads_saved_paths_without_the_original_data_list` | 検出 |
| [Z3-B2](patches/Z3-B2.patch) | B | サンプリング記録を欠く未完チェックポイントをlatestとして再開する。 | `tests.test_train.ResumeTests.test_legacy_checkpoint_without_samples_cannot_resume` | 検出 |
| [Z3-B3](patches/Z3-B3.patch) | B | サンプリング記録がない完了済みの学習済みチェックポイントを初期値として拒む。 | `tests.test_train.TrainingCycleTests.test_legacy_finished_checkpoint_can_initialize_the_next_cycle` | 検出 |
| [Z3-B4](patches/Z3-B4.patch) | B | 要求された学習率と保存した基準率の違いを拒否しない。 | `tests.test_train.ResumeTests.test_resume_rejects_changed_base_learning_rate_before_loading` | 検出 |
| [Z3-B5](patches/Z3-B5.patch) | B | 再開時に教師ファイルの来歴のハッシュを計算し直す。 | `tests.test_train.ResumeTests.test_resume_keeps_the_recorded_content_hash` | 検出 |
| [Z3-B6](patches/Z3-B6.patch) | B | 全更新済みからの出力の作り直しでもチェックポイントを書き換える。 | `tests.test_train.ResumeTests.test_final_checkpoint_recreates_outputs_without_updates` | 検出 |
| [Z3-B7](patches/Z3-B7.patch) | B | 開始時のランク数の記録を再開したランク数で上書きする。 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_resume_can_change_world_size_and_replay_threads` | 検出 |
| [Z3-B8](patches/Z3-B8.patch) | B | 次のサイクルで前の最適化器のモーメンタムを引き継がない。 | `tests.test_train.TrainingCycleTests.test_init_carries_momentum_and_optimizer_steps_with_new_settings` | 検出 |
| [Z4-A1](patches/Z4-A1.patch) | A | 整数指定を無視し、最新の訓練局面数だけを選ぶ。 | `tests.test_replay_buffer.ReplayBufferTests.test_integer_samples_selects_requested_count_without_replacement_and_drops_tail` | 検出 |
| [Z4-B1](patches/Z4-B1.patch) | B | latest件の基準に最新ではなく全ファイルの訓練局面数を使う。 | `tests.test_replay_buffer.ReplayBufferTests.test_same_seed_reproduces_selection_and_other_seed_changes_it` | 検出 |
| [Z4-B2](patches/Z4-B2.patch) | B | 先に選んだ局面を次の抽出位置でも選べるようにする。 | `tests.test_replay_buffer.SamplingTests.test_sparse_sampling_matches_the_exchange_contract_and_preserves_random_state` | 検出 |
| [Z4-B3](patches/Z4-B3.patch) | B | ランク0では過去サイクルの検証局面も保持する。 | `tests.test_replay_buffer.ReplayBufferTests.test_selected_positions_exclude_validation_and_keep_only_latest_validation` | 検出 |
| [Z4-B4](patches/Z4-B4.patch) | B | 再開でチェックポイントにある累計損失を破棄する。 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_sigkill_resume_matches_uninterrupted_training` | 検出 |
| [Z5-A1](patches/Z5-A1.patch) | A | 既存の出力先の拒否を省き、ONNXで上書きする。 | `tests.test_export.ExportArgumentTests.test_existing_output_is_preserved_without_a_checkpoint` | 検出 |
| [Z5-B1](patches/Z5-B1.patch) | B | 既存の出力先を確認するより先にチェックポイントを開く。 | `tests.test_export.ExportArgumentTests.test_existing_output_is_preserved_without_a_checkpoint` | 検出 |
| [Z5-B2](patches/Z5-B2.patch) | B | 重みの不一致を確認する前に固定局面集を開く。 | `tests.test_fixture.FixtureTests.test_other_weights_are_rejected_before_output` | 検出 |
| [Z6-A1](patches/Z6-A1.patch) | A | チェックポイントの検査和をデータの検査和で取り違える。 | `tests.test_external.ExternalEvaluationTests.test_cli_records_provenance_and_does_not_modify_checkpoint` | 検出 |
| [Z6-B1](patches/Z6-B1.patch) | B | 外部評価の所要時間に結果の直列化を含める。 | `tests.test_external.ExternalEvaluationTests.test_cli_records_provenance_and_does_not_modify_checkpoint` | 検出 |
| [Z7-A1](patches/Z7-A1.patch) | A | 測った読込時の最大常駐メモリを要約に記録しない。 | `tests.test_train.TrainingCycleTests.test_summary_contains_three_final_diagnostics_and_loading_rss` | 検出 |
| [Z7-B1](patches/Z7-B1.patch) | B | 読込と学習の経過秒を要約で取り違える。 | `tests.test_fabric.FabricTests.test_only_rank_zero_computes_provenance` | 検出 |
| [Z8-B1](patches/Z8-B1.patch) | B | ネットの検査の経過秒のファイルを読まず0を記録する。 | `tests.test_runner.CycleTests.test_two_cycles_record_provenance_checks_cost_and_immutable_networks` | 検出 |
| [Z9-B1](patches/Z9-B1.patch) | B | 期限切れで集まりではなく直接の子プロセスだけを終了させる。 | `test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating` | 検出 |
| [P5R-B01a](patches/P5R-B01a.patch) | 追加の組B | 再開の入口が保存パスの照合だけを呼ばない。 | `tests.test_train.ResumeTests.test_resume_rejects_mismatched_file_metadata_without_writing` | 検出 |
| [P5R-B01b](patches/P5R-B01b.patch) | 追加の組B | 再開の入口がファイル情報の照合だけを呼ばない。 | `tests.test_train.ResumeTests.test_resume_rejects_mismatched_file_metadata_without_writing` | 検出 |
| [P5R-B02](patches/P5R-B02.patch) | 追加の組B | 診断の局面数に対局数を書く。 | `tests.test_train.TrainingRecordsTests.test_final_diagnostic_sets_use_the_selected_game_occurrences`、`tests.test_compile.CompileTests.test_final_diagnostics_distinguish_latest_from_replay_history`、`tests.test_train.TrainingCycleTests.test_summary_contains_three_final_diagnostics_and_loading_rss` | 検出 |
| [P5R-B03](patches/P5R-B03.patch) | 追加の組B | 要約の基準学習率の欄に最後の更新の学習率を書く。 | `tests.test_lr_schedule.LearningRateUpdateTests.test_each_optimizer_group_has_scheduled_lr_at_step` | 検出 |
| [P5R-B04](patches/P5R-B04.patch) | 追加の組B | 同じグラフとテンソル形状ならONNXと重みの値を照合しない。 | `tests.test_fixture.FixtureTests.test_other_weights_are_rejected_before_output` | 検出 |
| [P5R-B05a](patches/P5R-B05a.patch) | 追加の組B | 完全な報告があっても正の終了コードで中止する。 | `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_records_generator_argv_in_odd_round_order` | 検出 |
| [P5R-B05b](patches/P5R-B05b.patch) | 追加の組B | 要約がないとき、生成器の終了コードとログを診断に添えない。 | `test_measure_generation.MeasurementTests.test_missing_summary_preserves_log_and_games_for_nonzero_exit` | 検出 |
| [P5R-B05c](patches/P5R-B05c.patch) | 追加の組B | 追記の前に前の周の出力まで衝突として検査する。 | `test_measure_generation.MeasurementTests.test_round_parity_uses_absolute_round_numbers` | 検出 |
| [P5R-B06a](patches/P5R-B06a.patch) | 追加の組B | 全更新済みから出力を再生成するときだけ累計の損失を捨てる。 | `tests.test_train.ResumeTests.test_final_checkpoint_recreates_outputs_without_updates` | 検出 |
| [P5R-B06b](patches/P5R-B06b.patch) | 追加の組B | 次サイクルで最初のBatchNormの重みとバイアスのモーメンタムを取り違える。 | `tests.test_train.TrainingCycleTests.test_init_carries_momentum_and_optimizer_steps_with_new_settings` | 検出 |
| [Z8-B2](patches/Z8-B2.patch) | 追加の組B | 最初のサイクル以外では、前のサイクルの検査秒数を使い回す。 | `tests.test_runner.CycleTests.test_two_cycles_record_provenance_checks_cost_and_immutable_networks` | 検出 |
| [P5R-B09a](patches/P5R-B09a.patch) | 追加の組B | 外部評価の拒否で一行のエラーの前に余分な警告を出す。 | `tests.test_external.ExternalArgumentTests.test_external_eval_requires_its_arguments` | 検出 |
| [P5R-B09b](patches/P5R-B09b.patch) | 追加の組B | 完了済みの再開を拒否する前に既存のONNXを消す。 | `tests.test_train.TrainValidationTests.test_summary_marks_a_finished_run` | 検出 |
| [P5R-B09c](patches/P5R-B09c.patch) | 追加の組B | latest指定のときだけランク数に対する整除性の検査を飛ばす。 | `tests.test_fabric.FabricArgumentTests.test_microbatch_count_is_divisible_by_world_size` | 検出 |
| [P5R-B09d](patches/P5R-B09d.patch) | 追加の組B | 新規学習の来歴の生成へ、引数でなく正規化したパスを渡す。 | `tests.test_fabric.FabricTests.test_only_rank_zero_computes_provenance` | 検出 |
| [P5R-B09e](patches/P5R-B09e.patch) | 追加の組B | 保存済みの教師が1ファイルだけの場合に限って再開を拒否する。 | `tests.test_train.ResumeTests.test_resume_reads_a_single_replay_file_from_the_checkpoint` | 検出 |
| [P5R-B09f](patches/P5R-B09f.patch) | 追加の組B | 最初のcommunicateに期限の値を渡さない。 | `test_common.CommonTests.test_timeout_terminates_child_and_descendant_before_propagating` | 検出 |
| [P5R-B09g](patches/P5R-B09g.patch) | 追加の組B | 再開からの要約だけ、累計の更新回数を浮動小数にする。 | `tests.test_replay_buffer.ReplayBufferTrainTests.test_sigkill_resume_matches_uninterrupted_training` | 検出 |

## 検出の基準記録との差

検出の基準記録と異なる判定はない。
