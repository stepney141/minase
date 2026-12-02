# zeroと同梱のPythonのテストの基点変異

基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。対象はGC16〜GC23の8候補である。
パッチは基点用であり、フェーズ5では置き換えの意味を保って改修後のソースへ当て直す。
組Aは基点で検出した判断の変異、組Bは基点の成否を問わず改修後に検出する変異である。
再現手順、点検との対応、および検出を保つ条件は [README.md](README.md) を参照。

## 候補別の集計

| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |
|---|---:|---:|---:|---:|---:|---:|
| GC16 | 5 | 3 | 7 | 1 | 0 | 0 |
| GC17 | 3 | 3 | 6 | 0 | 0 | 0 |
| GC18 | 5 | 4 | 9 | 0 | 0 | 0 |
| GC19 | 2 | 3 | 5 | 0 | 0 | 0 |
| GC20 | 4 | 2 | 5 | 1 | 0 | 0 |
| GC21 | 2 | 2 | 3 | 1 | 0 | 0 |
| GC22 | 5 | 3 | 8 | 0 | 0 | 0 |
| GC23 | 2 | 2 | 4 | 0 | 0 | 0 |
| 合計 | 28 | 22 | 47 | 3 | 0 | 0 |

## GC16

未変異：4件中4件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_train.TrainTests.test_invalid_arguments_and_missing_files_return_one_error_line`
- `tests.test_train.TrainTests.test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`
- `tests.test_train.TrainTests.test_empty_training_diagnostic_sample_is_rejected_before_updates`
- `tests.test_train.DataListTests.test_invalid_data_lists_report_filename_and_one_error_line`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/train.py`：`_validate_common`
- `tools/train/zero/minase_zero/train.py`：`_validate_device`
- `tools/train/zero/minase_zero/train.py`：`resume`
- `tools/train/zero/minase_zero/train.py`：`train_new`
- `tools/train/zero/minase_zero/__main__.py`：`main`
- `tools/train/zero/minase_zero/train.py`：`_counts`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC16-A1 | `tools/train/zero/minase_zero/train.py::_validate_common` | 40文字のコミットを16進数字でなく英数字として受理する。 | [GC16-A1.patch](patches/GC16-A1.patch) | `test_invalid_commit_is_rejected_before_output` | 学習、ONNX書き出し、torchrun | 検出（`test_invalid_arguments_and_missing_files_return_one_error_line`）。40文字の非16進コミットで初期化が成功した。その出力が残ったため同じテスト内の後続行も失敗したが、別の検出とは数えない。 |
| GC16-A2 | `tools/train/zero/minase_zero/train.py::_validate_device` | CPUで要求されたbf16を拒否しない。 | [GC16-A2.patch](patches/GC16-A2.patch) | `test_cpu_bf16_is_rejected` | 学習、ONNX書き出し、torchrun | 検出（`test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`）。CPUでのbf16誤指定が、CPUと精度の組の拒否ではなく、CUDA装置がbf16を支援しない診断になった。 |
| GC16-A3 | `tools/train/zero/minase_zero/train.py::resume` | summaryがある完了済みの出力先でも再開を試みる。 | [GC16-A3.patch](patches/GC16-A3.patch) | `test_summary_marks_a_finished_run` | 学習、ONNX書き出し、torchrun | 検出（`test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`）。summaryのある出力先が再開されて終了コード0を返し、summaryのバイトが変わった。 |
| GC16-A4 | `tools/train/zero/minase_zero/train.py::train_new` | 未完チェックポイントを次サイクルの初期値として許す。 | [GC16-A4.patch](patches/GC16-A4.patch) | `test_unfinished_training_cannot_initialize_the_next_cycle` | 学習、ONNX書き出し、torchrun | 検出（`test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`）。未完チェックポイントからの新しいサイクルが走り、拒否すべき入力で終了コード0を返して出力先も作った。 |
| GC16-A5 | `tools/train/zero/minase_zero/train.py::train_new` | 空でない出力先の検査を飛ばす。 | [GC16-A5.patch](patches/GC16-A5.patch) | `test_nonempty_training_output_is_preserved` | 学習、ONNX書き出し、torchrun | 検出（`test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`）。空でない出力先で学習が成功し、既存のチェックポイントのバイトが変わった。 |
| GC16-B1 | `tools/train/zero/minase_zero/__main__.py::main` | 診断を正しく出すが、失敗をOSに終了コード2として返す。 | [GC16-B1.patch](patches/GC16-B1.patch) | `test_training_cli_reports_one_error_line_and_exits_one` | 学習、実ネット | 検出（`test_invalid_arguments_and_missing_files_return_one_error_line`、`test_invalid_data_lists_report_filename_and_one_error_line`）。引数やデータリストの診断はそのままだが、直接のCLIとプロセス内呼び出しでは終了値2になった。 |
| GC16-B2 | `tools/train/zero/minase_zero/train.py::train_new` | 存在しない初期チェックポイントの拒否より先に出力先を作る。 | [GC16-B2.patch](patches/GC16-B2.patch) | `test_missing_checkpoint_does_not_create_output` | 学習、ONNX書き出し、torchrun | 検出（`test_invalid_arguments_and_missing_files_return_one_error_line`、`test_finished_nonempty_unfinished_init_and_cpu_bf16_are_rejected`）。ファイルの欠落とチェックポイント未完の診断は正しかったが、拒否の後にも作ってはいけない出力先が存在した。 |
| GC16-B3 | `tools/train/zero/minase_zero/train.py::_counts` | 全体の診断標本が空でも、最新の診断標本だけが空の場合と同じ原因を報告する。 | [GC16-B3.patch](patches/GC16-B3.patch) | `test_empty_training_diagnostic_sample_is_rejected_before_updates` | 学習、ONNX書き出し、torchrun | 生存。基点テストの診断の部分一致は、最新サイクルの不足を示す別の文でも通る。 |

## GC17

未変異：7件中7件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_train.TrainTests.test_resume_checks_raw_paths_sizes_and_training_validation_counts`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_resume_rejects_changed_sampling_conditions`
- `tests.test_train.TrainTests.test_resume_uses_recorded_provenance_without_rechecking_content_hash`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_replay_buffer_resume_preserves_order_learning_curve_and_onnx_bytes`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_larger_replay_buffer_trains_one_latest_cycle_worth_without_duplicates`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_integer_samples_resume_preserves_selection_and_finishes`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/train.py`：`_resume`
- `tools/train/zero/minase_zero/train.py`：`_sampling_metadata`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC17-A1 | `tools/train/zero/minase_zero/train.py::_resume` | 生のパス文字列ではなく正規化したパスで比較する。 | [GC17-A1.patch](patches/GC17-A1.patch) | `test_resume_compares_original_path_strings` | 学習、ONNX書き出し、torchrun | 検出（`test_resume_checks_raw_paths_sizes_and_training_validation_counts`）。保存されたパスに `./` を足した行が拒否されず、再開が終了コード0を返した。 |
| GC17-A2 | `tools/train/zero/minase_zero/train.py::_resume` | ファイルのサイズだけを照合し、訓練数と検証数を無視する。 | [GC17-A2.patch](patches/GC17-A2.patch) | `test_resume_checks_each_file_size_and_position_counts` | 学習、ONNX書き出し、torchrun | 検出（`test_resume_checks_raw_paths_sizes_and_training_validation_counts`）。サイズの異常は拒否したが、訓練数と検証数の不一致はどちらも再開が成功した。 |
| GC17-A3 | `tools/train/zero/minase_zero/train.py::_resume` | 保存config側だけの不一致を見逃す。 | [GC17-A3.patch](patches/GC17-A3.patch) | `test_resume_checks_both_saved_sampling_records` | 学習、ONNX書き出し、torchrun | 検出（`test_resume_rejects_changed_sampling_conditions`）。configだけ変えた件数、ファイル別件数、およびハッシュの行が再開に成功した。 |
| GC17-B1 | `tools/train/zero/minase_zero/train.py::_resume` | 保存state側だけの不一致を見逃す。 | [GC17-B1.patch](patches/GC17-B1.patch) | `test_resume_checks_both_saved_sampling_records` | 学習、ONNX書き出し、torchrun | 検出（`test_resume_rejects_changed_sampling_conditions`）。再計算時にconfigから取得する `latest_data` と `samples` ではstate側の比較だけが最初の不一致を報告できる。変異後は後段の `sample_count` の不一致と誤分類された。 |
| GC17-B2 | `tools/train/zero/minase_zero/train.py::_resume` | 元のMNSDを読むが、保存済みのサンプリングの照合を呼ばない。 | [GC17-B2.patch](patches/GC17-B2.patch) | `test_resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint` | 長い学習、GPU | 検出（`test_resume_rejects_changed_sampling_conditions`）。ハッシュや件数を書き換えた行で再開が成功し、シードや最新ファイルを変えた行も比較ではなく後段の診断で拒否された。 |
| GC17-B3 | `tools/train/zero/minase_zero/train.py::_sampling_metadata` | 抽出順を捨て、昇順に並べた添字をハッシュする。 | [GC17-B3.patch](patches/GC17-B3.patch) | `test_sampling_digest_preserves_seed_and_selection_order` | 学習、ONNX書き出し、torchrun | 検出（`test_summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals`、`test_larger_replay_buffer_trains_one_latest_cycle_worth_without_duplicates`、`test_integer_samples_resume_preserves_selection_and_finishes`）。保存記録、別構成の最新1サイクル、および整数指定の中断チェックポイントで、独立に計算した抽出順のハッシュと一致しなかった。設定差の拒否テストは生存した。 |

## GC18

未変異：13件中12件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_cli.SamplesArgumentTests.test_samples_accepts_latest_or_positive_integer`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_cli_requires_latest_data_and_rejects_non_suffix_order`
- `tests.test_fabric.FabricTests.test_invalid_batch_conditions_fail_before_loading`
- `tests.test_fabric.FabricTests.test_preclip_gradients_are_independent_of_world_size`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_summary_and_checkpoint_record_sampling_contract_and_global_update_ordinals`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_larger_replay_buffer_trains_one_latest_cycle_worth_without_duplicates`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_replay_buffer_resume_preserves_order_learning_curve_and_onnx_bytes`
- `tests.test_cli.SamplesArgumentTests.test_samples_is_required_and_rejects_invalid_values`
- `tests.test_replay_buffer.ReplayBufferTests.test_latest_paths_must_match_the_suffix_as_strings_in_order`
- `tests.test_replay_buffer.ReplayBufferTests.test_samples_outside_training_bounds_fail_before_replay`
- `tests.test_replay_buffer.ReplayBufferTests.test_integer_samples_selects_requested_count_without_replacement_and_drops_tail`
- `tests.test_replay_buffer.ReplayBufferTests.test_latest_size_equal_to_batch_size_makes_one_full_update`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_integer_samples_resume_preserves_selection_and_finishes`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/__main__.py`：`_samples`
- `tools/train/zero/minase_zero/data.py`：`read_replay_buffer`
- `tools/train/zero/minase_zero/train.py`：`_validate_batches`
- `tools/train/zero/minase_zero/train.py`：`train_new`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC18-A1 | `tools/train/zero/minase_zero/__main__.py::_samples` | 標本の下限1を誤って拒否する。 | [GC18-A1.patch](patches/GC18-A1.patch) | `test_samples_parses_latest_and_positive_integers` | 学習、ONNX書き出し、torchrun | 検出（`test_samples_accepts_latest_or_positive_integer`）。`--samples 1` を正の整数として受理せず、解析で拒否した。 |
| GC18-A2 | `tools/train/zero/minase_zero/data.py::read_replay_buffer` | 末尾のパスの順を無視する。 | [GC18-A2.patch](patches/GC18-A2.patch) | `test_latest_paths_must_match_the_suffix_as_strings_in_order` | 学習、ONNX書き出し、torchrun | 検出（`test_cli_requires_latest_data_and_rejects_non_suffix_order`、`test_latest_paths_must_match_the_suffix_as_strings_in_order`）。末尾の2パスを逆順にした入力が、直接の読込でも実CLIでも受理された。 |
| GC18-A3 | `tools/train/zero/minase_zero/data.py::read_replay_buffer` | 全標本数と等しい要求まで過大と判定する。 | [GC18-A3.patch](patches/GC18-A3.patch) | `test_sample_count_includes_exact_replay_size` | 学習、ONNX書き出し、torchrun | 検出（`test_integer_samples_selects_requested_count_without_replacement_and_drops_tail`、`test_samples_accepts_latest_or_positive_integer`）。標本数が総数と等しい146件の要求と、最新が全体の2件を占める実CLIの両方で、過大と誤分類した。 |
| GC18-A4 | `tools/train/zero/minase_zero/data.py::read_replay_buffer` | ちょうど1バッチの標本も不足として拒否する。 | [GC18-A4.patch](patches/GC18-A4.patch) | `test_latest_size_equal_to_batch_size_makes_one_full_update` | 学習、ONNX書き出し、torchrun | 検出（`test_latest_size_equal_to_batch_size_makes_one_full_update`、`test_integer_samples_selects_requested_count_without_replacement_and_drops_tail`、`test_samples_accepts_latest_or_positive_integer`）。最新を使う直接の検査と整数1の直接および実CLIの検査で、1バッチちょうどでも標本不足とされた。 |
| GC18-A5 | `tools/train/zero/minase_zero/train.py::_validate_batches` | バッチとミクロバッチの整除性の検査を外す。 | [GC18-A5.patch](patches/GC18-A5.patch) | `test_batch_is_divisible_by_microbatch_before_loading` | 学習、ONNX書き出し、torchrun | 検出（`test_invalid_batch_conditions_fail_before_loading`）。バッチ15とミクロバッチ4を事前に拒否せず、欠けた教師リストの読込まで進んだ。 |
| GC18-B1 | `tools/train/zero/minase_zero/train.py::_validate_batches` | ミクロバッチ数ではなくbatch_sizeの対ランク整除性を検査する。 | [GC18-B1.patch](patches/GC18-B1.patch) | `test_microbatch_count_is_divisible_by_world_size` | 学習、ONNX書き出し、torchrun | 検出（`test_invalid_batch_conditions_fail_before_loading`）。2ランク、バッチ12、ミクロバッチ4を整除性で拒否せず、欠けた教師リストの読込へ進んだ。 |
| GC18-B2 | `tools/train/zero/minase_zero/train.py::_validate_batches` | ミクロバッチ数ではなく指定標本数の対ランク整除性を検査し、latestなら飛ばす。 | [GC18-B2.patch](patches/GC18-B2.patch) | `test_microbatch_count_is_divisible_by_world_size` | 学習、ONNX書き出し、torchrun | 検出（`test_invalid_batch_conditions_fail_before_loading`）。同じ2ランクの例で `latest` を理由に検査を飛ばし、欠けた教師リストの読込へ進んだ。 |
| GC18-B3 | `tools/train/zero/minase_zero/train.py::train_new` | 新規学習の初期検査に実際のランク数の代わりに1を渡す。 | [GC18-B3.patch](patches/GC18-B3.patch) | `test_two_rank_cli_rejects_indivisible_microbatch_count_before_loading` | 学習、実教師ファイル | 検出（`test_invalid_batch_conditions_fail_before_loading`）。同じ2ランクの例で検査に1ランクを渡し、欠けた教師リストの読込へ進んだ。 |
| GC18-B4 | `tools/train/zero/minase_zero/train.py::train_new` | 解析した標本数を捨ててlatestで読む。 | [GC18-B4.patch](patches/GC18-B4.patch) | `test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen` | 長い学習、GPU | 検出（`test_samples_accepts_latest_or_positive_integer`、`test_integer_samples_resume_preserves_selection_and_finishes`）。整数1を指定した出力は `latest` と2局面を記録し、整数101で中断したチェックポイントも選択順のハッシュが異なった。過大指定も拒否しなかった。 |

## GC19

未変異：2件中2件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_lr_schedule.LearningRateBoundaryTests.test_initial_update_and_warmup_boundary`
- `tests.test_lr_schedule.DistributedLearningRateTests.test_learning_rate_contract_in_torchrun`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/train.py`：`learning_rate`
- `tools/train/zero/minase_zero/train.py`：`_run`
- `tools/train/zero/minase_zero/train.py`：`train_new`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC19-A1 | `tools/train/zero/minase_zero/train.py::learning_rate` | ウォームアップの初回を0にずらす。 | [GC19-A1.patch](patches/GC19-A1.patch) | `test_learning_rate_before_at_and_after_warmup` | 学習、ONNX書き出し、torchrun | 検出（`test_initial_update_and_warmup_boundary`、`test_learning_rate_contract_in_torchrun`）。最初の率が0になり、累計248と249でも1更新ずれた。ワーカーの `test_every_group_uses_the_hand_calculated_rate_before_each_update` と `test_cycle_boundary_preserves_warmup_and_base_rate_is_constant_afterward` も失敗した。 |
| GC19-A2 | `tools/train/zero/minase_zero/train.py::learning_rate` | ウォームアップ後も学習率を線形に増やす。 | [GC19-A2.patch](patches/GC19-A2.patch) | `test_learning_rate_before_at_and_after_warmup` | 学習、ONNX書き出し、torchrun | 検出（`test_initial_update_and_warmup_boundary`、`test_learning_rate_contract_in_torchrun`）。累計250以降に基準率を超え、ワーカーの `test_cycle_boundary_preserves_warmup_and_base_rate_is_constant_afterward` と `test_resume_preserves_onnx_bytes_and_learning_curve_and_rejects_changed_lr` も失敗した。 |
| GC19-B1 | `tools/train/zero/minase_zero/train.py::_run` | 最初の最適化器グループだけに学習率を設定する。 | [GC19-B1.patch](patches/GC19-B1.patch) | `test_each_optimizer_group_has_scheduled_lr_at_step` | 長い学習、GPU | 検出（`test_learning_rate_contract_in_torchrun`）。ワーカーの `test_every_group_uses_the_hand_calculated_rate_before_each_update` で第2群だけ初期の0.9のままだった。 |
| GC19-B2 | `tools/train/zero/minase_zero/train.py::_run` | 現在の更新が終わった後に学習率を反映する。 | [GC19-B2.patch](patches/GC19-B2.patch) | `test_each_optimizer_group_has_scheduled_lr_at_step` | 長い学習、GPU | 検出（`test_learning_rate_contract_in_torchrun`）。ワーカーの `test_every_group_uses_the_hand_calculated_rate_before_each_update` で最初の更新が初期の0.7を使った。`test_resume_preserves_onnx_bytes_and_learning_curve_and_rejects_changed_lr` でも学習曲線が変わった。 |
| GC19-B3 | `tools/train/zero/minase_zero/train.py::train_new` | 次サイクルで累計更新数を0に戻して学習率の予定を引き継がない。 | [GC19-B3.patch](patches/GC19-B3.patch) | `test_next_cycle_uses_saved_optimizer_step_at_warmup_boundary` | 長い学習、GPU | 検出（`test_learning_rate_contract_in_torchrun`）。ワーカーの `test_cycle_boundary_preserves_warmup_and_base_rate_is_constant_afterward` で累計開始値が245でなく0、`test_resume_preserves_onnx_bytes_and_learning_curve_and_rejects_changed_lr` で中断点が249でなく2になった。 |

## GC20

未変異：4件中4件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_external.ExternalEvaluationTests.test_every_cli_argument_is_required_and_device_is_restricted`
- `tests.test_export.ExportTests.test_checkpoint_and_output_are_required`
- `tests.test_fabric.FabricTests.test_microbatch_and_replay_threads_are_required_in_their_respective_commands`
- `tests.test_external.ExternalEvaluationTests.test_cli_records_provenance_and_does_not_modify_checkpoint`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/__main__.py`：`_parse external-eval`
- `tools/train/zero/minase_zero/__main__.py`：`_parse export-onnx`
- `tools/train/zero/minase_zero/__main__.py`：`_parse train`
- `tools/train/zero/minase_zero/__main__.py`：`main external-eval`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC20-A1 | `tools/train/zero/minase_zero/__main__.py::_parse external-eval` | 外部評価の必須3引数を省略できるようにする。 | [GC20-A1.patch](patches/GC20-A1.patch) | `test_external_eval_requires_its_arguments` | 学習、ONNX書き出し、torchrun | 検出（`test_every_cli_argument_is_required_and_device_is_restricted`）。欠けた入力が解析を通り、下流に `None` を渡した。`--data` の欠落も引数名ではなくパス型の診断になった。 |
| GC20-A2 | `tools/train/zero/minase_zero/__main__.py::_parse export-onnx` | ONNX書き出しの必須2引数を省略可能にする。 | [GC20-A2.patch](patches/GC20-A2.patch) | `test_export_checkpoint_and_output_are_required` | 学習、ONNX書き出し、torchrun | 検出（`test_checkpoint_and_output_are_required`）。必須引数を欠いたまま読み書きに入り、欠落を解析で拒まず `None` に対する `exists` と `seek` のエラーになった。 |
| GC20-A3 | `tools/train/zero/minase_zero/__main__.py::_parse train` | 新規学習と再開のreplay-threadsを省略可能にする。 | [GC20-A3.patch](patches/GC20-A3.patch) | `test_new_and_resumed_training_require_replay_threads` | 学習、ONNX書き出し、torchrun | 検出（`test_microbatch_and_replay_threads_are_required_in_their_respective_commands`）。新規学習ではtorchrunの環境検査へ、再開ではチェックポイントの読込へ進み、必須の `--replay-threads` を診断しなかった。 |
| GC20-A4 | `tools/train/zero/minase_zero/__main__.py::_parse train` | 新規学習のmicro-batch-sizeに既定値を与える。 | [GC20-A4.patch](patches/GC20-A4.patch) | `test_new_training_requires_microbatch_size` | 学習、ONNX書き出し、torchrun | 検出（`test_microbatch_and_replay_threads_are_required_in_their_respective_commands`）。`--micro-batch-size` の欠落で拒否せず、torchrunの環境検査へ進んだ。 |
| GC20-B1 | `tools/train/zero/minase_zero/__main__.py::_parse external-eval` | 既存の不正値の表にないcpu:0を構文上の装置の選択肢へ足す。 | [GC20-B1.patch](patches/GC20-B1.patch) | `test_external_eval_accepts_only_cpu_and_cuda_device_names` | 学習、ONNX書き出し、torchrun | 生存。基点の装置の拒否表は `auto`、`cuda:0`、`mps` であり、追加された `cpu:0` を問わない。 |
| GC20-B2 | `tools/train/zero/minase_zero/__main__.py::main external-eval` | 構文で受理したcudaを実行時にcpuへ差し替える。 | [GC20-B2.patch](patches/GC20-B2.patch) | `test_external_eval_reports_cuda_unavailable_after_parsing` | GPU、実チェックポイント、学習 | 検出（`test_every_cli_argument_is_required_and_device_is_restricted`）。CUDAが使えない入力がCPUで実行され、拒否すべき場合に終了コード0を返した。通常のCPUの入力は通った。 |

## GC21

未変異：5件中5件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `tests.test_compile.CompileTests.test_one_graph_serves_a_complete_cycle_and_diagnostics`
- `tests.test_compile.CompileTests.test_checkpoint_uses_the_original_network_keys_and_updated_weights`
- `tests.test_compile.CompileTests.test_gradient_tool_writes_cpu_results_from_init_and_an_external_directory`
- `tests.test_compile.CompilationSettingsTests.test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward`
- `tests.test_replay_buffer.ReplayBufferTrainTests.test_diagnostics_use_sampled_games_and_latest_cycle_only`

判断のある段と、配線を確認した段：
- `tools/train/zero/minase_zero/train.py`：`compile_training`
- `tools/train/zero/minase_zero/train.py`：`_run`
- `tools/train/zero/minase_zero/train.py`：`diagnose`
- `tools/train/zero/minase_zero/train.py`：`_finish`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC21-A1 | `tools/train/zero/minase_zero/train.py::compile_training` | 丸めの保存と決定的なコンパイルを無効にする。 | [GC21-A1.patch](patches/GC21-A1.patch) | `test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward` | 長い学習、GPU | 検出（`test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward`、`test_one_graph_serves_a_complete_cycle_and_diagnostics`）。コンパイル前後の設定で、丸めを残すべきフラグが `False` になった。 |
| GC21-A2 | `tools/train/zero/minase_zero/train.py::_run` | 更新済みの元のネットでなく、コンパイル済みラッパーのキーを保存する。 | [GC21-A2.patch](patches/GC21-A2.patch) | `test_checkpoint_uses_original_keys_and_updated_weights_after_two_updates` | 長い学習、GPU | 検出（`test_checkpoint_uses_the_original_network_keys_and_updated_weights`）。保存した名前の集合が初期化した元のネットの名前と一致しなかった。 |
| GC21-B1 | `tools/train/zero/minase_zero/train.py::diagnose` | 最終診断の順伝播だけを追加でコンパイルし、診断専用グラフを作る。 | [GC21-B1.patch](patches/GC21-B1.patch) | `test_two_updates_and_all_diagnostics_share_the_compilation_budget` | 長い学習、GPU | 検出（`test_one_graph_serves_a_complete_cycle_and_diagnostics`）。診断を通した後のグラフ数が1でなく3になった。重みとキーのテストは通った。 |
| GC21-B2 | `tools/train/zero/minase_zero/train.py::_finish` | 最新ファイルの診断用集合へ過去サイクルの標本も混ぜる。 | [GC21-B2.patch](patches/GC21-B2.patch) | `test_final_diagnostics_distinguish_latest_from_replay_history` | 長い学習、GPU | 生存。コンパイル用の入力には過去のファイルがなく、リプレイ用の入力も選択された診断標本は最新の対局32だけだった。両集合に差がないため、全体を使っても通った。 |

## GC22

未変異：9件中9件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `test_measure_generation.MeasurementTests.test_invalid_summary_counts_fail_without_recording_or_deleting`
- `test_measure_generation.MeasurementTests.test_stdout_requires_valid_unique_checksum_and_positive_elapsed`
- `test_measure_generation.MeasurementTests.test_incomplete_nonzero_exit_stops_without_recording_or_deleting_games`
- `test_measure_generation.MeasurementTests.test_complete_nonzero_exit_is_recorded_and_next_variant_runs`
- `test_measure_generation.MeasurementTests.test_stderr_cannot_supply_missing_stdout_fields`
- `test_measure_generation.MeasurementTests.test_run_records_counts_arguments_environment_and_deletes_only_games`
- `test_measure_generation.MeasurementTests.test_record_write_failure_preserves_games_and_stops`
- `test_measure_generation.MeasurementTests.test_round_order_uses_absolute_round_parity_and_keeps_seed`
- `test_measure_generation.MeasurementTests.test_round_start_appends_new_round_without_regenerating_previous_round`

判断のある段と、配線を確認した段：
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`_report → _integer`
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`_report`
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`run`
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`_generate`
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`run → _generate`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC22-A1 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::_report → _integer` | 概要の真偽値を整数として受理する。 | [GC22-A1.patch](patches/GC22-A1.patch) | `test_report_rejects_non_integer_summary_counts` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_invalid_summary_counts_fail_without_recording_or_deleting`）。真偽値の `fast_searches` が記録され、終了コードが1でなく0になった。 |
| GC22-A2 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::_report` | 標準出力の重複欄をエラーにせず後の値を採る。 | [GC22-A2.patch](patches/GC22-A2.patch) | `test_report_rejects_duplicate_stdout_fields` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_stdout_requires_valid_unique_checksum_and_positive_elapsed`）。2種類の重複欄が受理され、終了コードが1でなく0になった。 |
| GC22-A3 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::_report` | 経過秒の0を拒否せず、1秒に置き換えて集計する。 | [GC22-A3.patch](patches/GC22-A3.patch) | `test_report_requires_strictly_positive_elapsed_seconds` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_stdout_requires_valid_unique_checksum_and_positive_elapsed`）。0秒の報告が受理され、終了コードが1でなく0になった。 |
| GC22-A4 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::_report` | 出力の検査和の16進の検証を省く。 | [GC22-A4.patch](patches/GC22-A4.patch) | `test_report_requires_a_sha256_checksum` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_stdout_requires_valid_unique_checksum_and_positive_elapsed`）。`invalid` という検査和が受理され、終了コードが1でなく0になった。 |
| GC22-A5 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 報告が完全でも非ゼロ終了を記録せず中止する。 | [GC22-A5.patch](patches/GC22-A5.patch) | `test_complete_nonzero_exit_is_recorded_and_incomplete_exit_is_not` | 本物のエンジン、GPU | 検出（`test_complete_nonzero_exit_is_recorded_and_next_variant_runs`）。完全な報告と終了値 -6、7 の組で、次の変種へ進まず終了コード1を返した。 |
| GC22-B1 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::_generate` | stderrをstdoutへ合流させ、診断行を報告の入力にする。 | [GC22-B1.patch](patches/GC22-B1.patch) | `test_stderr_cannot_supply_missing_stdout_fields` | 本物のエンジン、GPU | 検出（`test_stderr_cannot_supply_missing_stdout_fields`）。標準エラーだけに置いた項目で報告が成立した。 |
| GC22-B2 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 非ゼロ終了かつ報告が不完全でも棋譜を削除する。 | [GC22-B2.patch](patches/GC22-B2.patch) | `test_incomplete_nonzero_exit_preserves_game_files` | 本物のエンジン、GPU | 検出（`test_incomplete_nonzero_exit_stops_without_recording_or_deleting_games`）。不完全な報告の4例すべてで、保存すべき実棋譜を読み戻せなかった。 |
| GC22-B3 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run → _generate` | 奇数周だけ発行するシードを1増やすが、記録の周と順序は変えない。 | [GC22-B3.patch](patches/GC22-B3.patch) | `test_recorded_round_order_matches_generator_argv_seed` | 本物のエンジン、GPU | 検出（`test_round_order_uses_absolute_round_parity_and_keeps_seed`）。奇数周の発行値が17でなく18になった。 |

## GC23

未変異：6件中6件通過。

対象のテストと同じ判断を確かめた追加テスト：
- `test_measure_generation.MeasurementTests.test_round_order_uses_absolute_round_parity_and_keeps_seed`
- `test_measure_generation.MeasurementTests.test_duplicate_run_is_rejected_without_changing_records_or_logs`
- `test_measure_generation.MeasurementTests.test_duplicate_in_later_round_is_rejected_before_any_generation`
- `test_measure_generation.MeasurementTests.test_round_start_appends_new_round_without_regenerating_previous_round`
- `test_measure_generation.MeasurementTests.test_existing_generator_output_is_rejected_before_any_generation`
- `test_measure_generation.MeasurementTests.test_run_records_counts_arguments_environment_and_deletes_only_games`

判断のある段と、配線を確認した段：
- `docs/measurements/alphazero-inference-transfer/measure-generation.py`：`run`

| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |
|---|---|---|---|---|---|---|
| GC23-A1 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 絶対の周番号でなく今回の先頭からの相対偶奇で順序を決める。 | [GC23-A1.patch](patches/GC23-A1.patch) | `test_round_parity_uses_absolute_round_numbers` | 本物のエンジン、生成で作る前提データ | 検出（`test_round_start_appends_new_round_without_regenerating_previous_round`）。4から始める対象テストは生存したが、1からの追記では偶数周の順序で記録した。 |
| GC23-A2 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 既存行のキーとの照合を飛ばし、出力先だけを検査する。 | [GC23-A2.patch](patches/GC23-A2.patch) | `test_duplicate_run_is_rejected_from_existing_records` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_duplicate_run_is_rejected_without_changing_records_or_logs`、`test_duplicate_in_later_round_is_rejected_before_any_generation`）。同じ周の拒否が出力先衝突に変わり、後の周のログを外した例は成功した。 |
| GC23-B1 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 最初の周の重複だけ確認し、後続の周の重複を見逃す。 | [GC23-B1.patch](patches/GC23-B1.patch) | `test_duplicate_in_later_round_prevents_all_generation` | 生成器の子プロセス、棋譜の書き込み | 検出（`test_duplicate_in_later_round_is_rejected_before_any_generation`）。後の周だけが重複する例で、事前拒否せず成功した。 |
| GC23-B2 | `docs/measurements/alphazero-inference-transfer/measure-generation.py::run` | 奇数周で発行順は反転するが、記録の順番欄は元の定義順を使う。 | [GC23-B2.patch](patches/GC23-B2.patch) | `test_record_position_matches_generator_launch_order` | 本物のエンジン、GPU | 検出（`test_round_order_uses_absolute_round_parity_and_keeps_seed`）。奇数周で変種Bの記録上の位置が0でなく2になった。 |
