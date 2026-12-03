# Rust学習器の変異の検査

対象コミットは `6fc87956` で、`crates/minase-trainer/` のテストの粒度に関する14候補を扱う。
組Aは変更前のテストで検出した変異、組Bと追加の組Bは変更後のテストで検出を求める変異である。
変異は本番コードに一時的に入れる誤りで、1件ずつ適用した。
無変異で成功し、変異を入れたときに表のテストだけを指定して、そのテストが失敗した場合を検出とした。
コンパイル失敗、制限時間超過、テスト未実行は検出に数えない。逆適用のたびに `git status --short` が空であることを確認した。
無変異の対照では担当テスト69件がすべて通過した。98件のパッチは置き換えを変えることなく適用できた。

```bash
unset XDG_CACHE_HOME RUSTUP_TOOLCHAIN
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3 CARGO_TARGET_DIR=target
nice -n 10 cargo test --locked --offline -p minase-trainer "$@" \
  --config profile.dev.package.minase-trainer.opt-level=1 \
  --config profile.dev.package.minase-trainer.debug=0 \
  -- --exact --test-threads=3 "$name"
```

`$@` は表のターゲットに応じて `--lib`、`--bin minase-trainer`、または `--test <統合テスト名>` を渡す。
`$name` は表のテストの完全名である。無変異の対照では同じターゲットの名前をまとめて渡した。

| 組 | 対象 | 検出 | 生存 | 差分の静的確認による判定 | 適用不可 | 実行不成立 |
|---|---:|---:|---:|---:|---:|---:|
| 組A | 41 | 41 | 0 | 0 | 0 | 0 |
| 組B | 47 | 47 | 0 | 0 | 0 | 0 |
| 追加の組B | 10 | 10 | 0 | 0 | 0 | 0 |

## 変異ごとの検査

| 番号 | 組 | 置き換え | Cargoターゲットとテストの完全名 | 結果 |
|---|---|---|---|---|
| [GC01-A1](patches/GC01-A1.patch) | 組A | storeで上限4096を拒否する。 | `test:spill`：`spill_store_checks_bucket_count_without_starting_epoch` | 検出 |
| [GC01-A2](patches/GC01-A2.patch) | 組A | 空bucketで次へ進まず、epochを途中で終える。 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 検出 |
| [GC01-A3](patches/GC01-A3.patch) | 組A | 末尾の満たないバッチを捨てる。 | `test:spill`：`epochs_preserve_records_across_bucket_and_batch_boundaries` | 検出 |
| [GC01-B1](patches/GC01-B1.patch) | 組B | 割り当てたbucket番号をu8に切り詰める。 | `test:spill`：`bucket_assigner_preserves_high_bucket_numbers` | 検出 |
| [GC01-B2](patches/GC01-B2.patch) | 組B | 引数側で上限4096を拒否する。 | `lib`：`nnue::train::args::tests::bucket_arguments_check_memory_and_spill_boundaries` | 検出 |
| [GC01-B3](patches/GC01-B3.patch) | 組B | storeが上限直後の4097も受理する。 | `test:spill`：`spill_store_checks_bucket_count_without_starting_epoch` | 検出 |
| [GC01-B4](patches/GC01-B4.patch) | 組B | storeがメモリ専用のbucket数1も受理する。 | `test:spill`：`spill_store_checks_bucket_count_without_starting_epoch` | 検出 |
| [GC02-A1](patches/GC02-A1.patch) | 組A | 設定の比較でseedだけを無視する。 | `lib`：`nnue::simple::tests::checkpoint_settings_reject_each_trajectory_change` | 検出 |
| [GC02-A2](patches/GC02-A2.patch) | 組A | 余分な配列を拒否しない。 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 検出 |
| [GC02-A3](patches/GC02-A3.patch) | 組A | 要素数が同じ配列のshape違いを見過ごす。 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 検出 |
| [GC02-A4](patches/GC02-A4.patch) | 組A | 要素のバイト幅が同じならdtype違いを見過ごす。 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 検出 |
| [GC02-B1](patches/GC02-B1.patch) | 組B | 復元時に1次モーメントの代わりに2次を読む。 | `lib`：`nnue::simple::tests::checkpoint_round_trip_preserves_next_update_bits` | 検出 |
| [GC02-B2](patches/GC02-B2.patch) | 組B | LayerStackで保存名 `psqt` の代わりに `psqt_weights` を要求する。 | `lib`：`nnue::layerstack::tests::checkpoint_reads_own_keys_and_resumes_with_same_next_update` | 検出 |
| [GC02-B3](patches/GC02-B3.patch) | 組B | LayerStackヘッダの幅検査を読み捨てに変える。 | `lib`：`nnue::layerstack::tests::checkpoint_rejects_wrong_architecture_features_width_and_scale` | 検出 |
| [GC02-B4](patches/GC02-B4.patch) | 組B | 必須配列の欠落を、余分な配列と同じ原因にする。 | `lib`：`nn::checkpoint::tests::array_schema_rejects_missing_extra_type_and_shape` | 検出 |
| [GC02-ReviewB1](patches/GC02-ReviewB1.patch) | 追加の組B | Simpleの `check_settings` が要求された設定に代えて保存側自身を比較する。 | `lib`：`nnue::simple::tests::checkpoint_round_trip_preserves_next_update_bits` | 検出 |
| [GC02-ReviewB2](patches/GC02-ReviewB2.patch) | 追加の組B | LayerStackの `check_settings` が要求された設定に代えて保存側自身を比較する。 | `lib`：`nnue::layerstack::tests::checkpoint_reads_own_keys_and_resumes_with_same_next_update` | 検出 |
| [GC02-ReviewB3](patches/GC02-ReviewB3.patch) | 追加の組B | LayerStackの読み込み末尾の検証を省く。 | `lib`：`nnue::layerstack::tests::checkpoint_reads_own_keys_and_resumes_with_same_next_update` | 検出 |
| [GC03-A1](patches/GC03-A1.patch) | 組A | f32への丸めで学習率が0になる入力を受理する。 | `lib`：`nnue::simple::optimizer::tests::adam_coefficients_reject_unrepresentable_effective_rates` | 検出 |
| [GC03-A2](patches/GC03-A2.patch) | 組A | 2次モーメントの補正に1次用の係数を使う。 | `lib`：`nnue::simple::optimizer::tests::adam_scalar_updates_both_moments_and_bias_correction` | 検出 |
| [GC03-A3](patches/GC03-A3.patch) | 組A | 仮想行に後段の係数を適用する。 | `lib`：`nnue::simple::tests::adam_update_assigns_groups_and_clamps_required_arrays` | 検出 |
| [GC03-A4](patches/GC03-A4.patch) | 組A | 更新後の配列のクリップを省く。 | `lib`：`nnue::simple::tests::adam_update_assigns_groups_and_clamps_required_arrays` | 検出 |
| [GC03-A5](patches/GC03-A5.patch) | 組A | 最大stepの次を0へ折り返して処理する。 | `lib`：`nnue::simple::tests::adam_update_preserves_state_on_step_overflow` | 検出 |
| [GC03-B1](patches/GC03-B1.patch) | 組B | 全要素の事前試算を省き、先頭を変更した後でも後半の異常を返す。 | `lib`：`nnue::simple::tests::adam_update_preserves_weights_moments_and_step_on_late_overflow` | 検出 |
| [GC04-A1](patches/GC04-A1.patch) | 組A | 符号付きゼロのモーメントを正の0と同じ扱いにする。 | `lib`：`nnue::simple::optimizer::tests::real_rows_require_marks_for_signed_zero_moments_and_outliers` | 検出 |
| [GC04-A2](patches/GC04-A2.patch) | 組A | クリップと同値の行にも印を要求する。 | `lib`：`nnue::simple::optimizer::tests::real_rows_require_marks_for_signed_zero_moments_and_outliers` | 検出 |
| [GC04-A3](patches/GC04-A3.patch) | 組A | 真偽の符号2をtrueとして受理する。 | `lib`：`nn::checkpoint::tests::mask_rejects_non_boolean_bytes_and_wrong_shape` | 検出 |
| [GC04-B1](patches/GC04-B1.patch) | 組B | 印が存在しても型または形が壊れていれば旧版扱いにする。 | `lib`：`nnue::simple::tests::checkpoint_restores_missing_marks_but_rejects_malformed_marks` | 検出 |
| [GC04-B2](patches/GC04-B2.patch) | 組B | 印つきの形式でも重みから印を再推定して、更新履歴だけを示す行を失う。 | `lib`：`nnue::simple::tests::checkpoint_round_trips_marks_including_history_only_rows` | 検出 |
| [GC05-A1](patches/GC05-A1.patch) | 組A | 学習の成果物から駒除去の診断を落とす。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC05-A3](patches/GC05-A3.patch) | 組A | モデルの除去差分だけを除去前から除去後を引いた符号で報告する。 | `lib`：`diagnostics::nnue_removal::tests::integer_removals_compare_deltas_in_the_original_perspective` | 検出 |
| [GC05-A4](patches/GC05-A4.patch) | 組A | 最後の王駒を除く候補を集計から除くが、終局除外数には入れない。 | `lib`：`diagnostics::nnue_removal::tests::integer_removals_count_terminal_prince_removal_without_evaluating` | 検出 |
| [GC05-B1](patches/GC05-B1.patch) | 組B | 駒除去の診断に選んだ検証標本の先頭1個しか渡さない。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC05-B2](patches/GC05-B2.patch) | 組B | 診断だけは出力先の整数ネットに代えて学習チェックポイントを読む。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC05-B3](patches/GC05-B3.patch) | 組B | 最良が別epochなら、診断だけは最新の有効な整数ネットを使う。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC05-B4](patches/GC05-B4.patch) | 組B | 訓練済みの行に対応するlatest.npzを途中では確定せず、完了時だけ保存する。 | `lib`：`nnue::train::tests::completed_superbatch_is_recoverable_before_finish` | 検出 |
| [GC05-ReviewB1](patches/GC05-ReviewB1.patch) | 追加の組B | 駒除去だけに検証集合の全件を渡す。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC06-A1](patches/GC06-A1.patch) | 組A | 終局手を数えるが除外せず、静的評価へ進める。 | `test:diagnostics`：`simple_moves_record_capture_of_last_king_without_static_evaluation` | 検出 |
| [GC06-A2](patches/GC06-A2.patch) | 組A | HalfKP_vmでも太子の除去を調べない。 | `test:diagnostics`：`simple_removal_includes_prince_and_records_last_royal_removal` | 検出 |
| [GC06-B1](patches/GC06-B1.patch) | 組B | 整数ネットの隣にある未使用の `best.npz` を必須にする。 | `test:diagnostics`：`simple_moves_record_capture_of_last_king_without_static_evaluation` | 検出 |
| [GC07-A1](patches/GC07-A1.patch) | 組A | 教師の尺度の比較を丸め済み出力除数だけにする。 | `lib`：`nnue::simple::bench::tests::bench_settings_reject_different_teacher_scales_for_same_divisor` | 検出 |
| [GC07-A2](patches/GC07-A2.patch) | 組A | 勾配を消去する割合に、直前のバッチでなく現在のバッチの使用行を使う。 | `lib`：`nnue::simple::bench::tests::skip_fractions_distinguish_previous_present_and_cumulative_marks` | 検出 |
| [GC07-B1](patches/GC07-B1.patch) | 組B | 幅照合の要求側にも保存幅を渡し、不一致を見逃す。 | `lib`：`nnue::simple::tests::cpu_bench_rejects_checkpoint_for_another_width` | 検出 |
| [GC07-B2](patches/GC07-B2.patch) | 組B | 保存済みモーメントを捨て、新しい最適化器で更新を始める。 | `lib`：`nnue::simple::tests::cpu_bench_first_update_uses_restored_moments` | 検出 |
| [GC08-A1](patches/GC08-A1.patch) | 組A | 未学習のepoch 0を最良候補に入れる。 | `test:nn`：`epoch_zero_ties_strict_improvements_and_patience_boundaries` | 検出 |
| [GC08-A2](patches/GC08-A2.patch) | 組A | patienceと等しいときに終了せず、次のepochまで進める。 | `test:nn`：`epoch_zero_ties_strict_improvements_and_patience_boundaries` | 検出 |
| [GC08-A3](patches/GC08-A3.patch) | 組A | NNUEで同率なら後の重みに最良を更新する。 | `lib`：`nnue::train::record::tests::validation_history_excludes_initial_and_keeps_first_tie` | 検出 |
| [GC08-A4](patches/GC08-A4.patch) | 組A | NNUEのpatience到達を1回遅らせる。 | `lib`：`nnue::train::tests::validation_patience_stops_at_the_configured_count` | 検出 |
| [GC08-B1](patches/GC08-B1.patch) | 組B | 同じepochでpatienceと予算に達した場合に予算を優先する。 | `lib`：`pst::train::tests::patience_takes_precedence_over_epoch_budget` | 検出 |
| [GC08-B2](patches/GC08-B2.patch) | 組B | 同じepochでpatienceと予算に達した場合に予算を優先する。 | `lib`：`fm::train::tests::patience_takes_precedence_over_epoch_budget` | 検出 |
| [GC08-B3](patches/GC08-B3.patch) | 組B | 最良が最新でなくても、保存済み最良の代わりに現在の重みを書き出す。 | `test:train_cli`：`validation_exports_best_weights_even_when_training_moves_farther` | 検出 |
| [GC08-B4](patches/GC08-B4.patch) | 組B | 再開時の復元で初期損失だけを読み、学習済みの損失を反映しない。 | `lib`：`nnue::train::record::tests::resume_reconciles_validation_history_at_committed_checkpoint` | 検出 |
| [GC08-B5](patches/GC08-B5.patch) | 組B | 量子化に成功すれば、補正0でも採用候補として報告する。 | `test:fm_train`：`zero_correction_is_exported_but_excluded` | 検出 |
| [GC08-ReviewB1](patches/GC08-ReviewB1.patch) | 追加の組B | 履歴復元直後に未改善の回数だけを0にする。 | `test:train_cli`：`training_report_matches_selected_network_and_samples` | 検出 |
| [GC09-A1](patches/GC09-A1.patch) | 組A | ゼロ勾配を5件目ではなく4件目で拒否する。 | `lib`：`fm::train::tests::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 検出 |
| [GC09-A2](patches/GC09-A2.patch) | 組A | ゼロ勾配を5件目ではなく4件目で拒否する。 | `lib`：`joint::train::tests::first_five_coefficient_gradients_distinguish_zero_and_nonzero` | 検出 |
| [GC09-B1](patches/GC09-B1.patch) | 組B | FMで埋め込みの代わりに係数aを判定する。 | `lib`：`fm::train::tests::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 検出 |
| [GC09-B2](patches/GC09-B2.patch) | 組B | 同時学習で係数aの代わりに埋め込みを判定する。 | `lib`：`joint::train::tests::first_five_coefficient_gradients_distinguish_zero_and_nonzero` | 検出 |
| [GC09-B3](patches/GC09-B3.patch) | 組B | 5件がすべてゼロではなく、どれか1件がゼロなら拒否する。 | `lib`：`fm::train::tests::first_five_embedding_gradients_distinguish_zero_and_nonzero` | 検出 |
| [GC09-B4](patches/GC09-B4.patch) | 組B | 異常で拒否するときでも書き出し先を先に作ってしまう。 | `test:joint_train`：`five_zero_coefficient_gradients_fail_with_norms_and_no_export` | 検出 |
| [GC09-B5](patches/GC09-B5.patch) | 組B | 失敗のsummaryを保存するときに観測したノルムを空にする。 | `test:fm_train`：`five_zero_embedding_gradients_fail_and_preserve_their_record` | 検出 |
| [GC09-B6](patches/GC09-B6.patch) | 組B | 記録用の係数aに埋め込みのノルムを入れる。 | `test:joint_train`：`five_zero_coefficient_gradients_fail_with_norms_and_no_export` | 検出 |
| [GC11-A1](patches/GC11-A1.patch) | 組A | seedの差を固有の原因ではなく一般のSettingsへ分類する。 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 検出 |
| [GC11-A2](patches/GC11-A2.patch) | 組A | 文書全体の比較から前処理の欄を外す。 | `lib`：`nn::checkpoint::tests::configuration_classifies_field_mismatches` | 検出 |
| [GC11-A3](patches/GC11-A3.patch) | 組A | NNUEの軌跡を決めるbucket数を設定に含めない。 | `lib`：`nnue::train::record::tests::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 検出 |
| [GC11-A4](patches/GC11-A4.patch) | 組A | 校正ファイルの同一性から文書の内容を落とす。 | `lib`：`pst::record::tests::resume_rejects_changes_to_calibration_path_or_document` | 検出 |
| [GC11-B1](patches/GC11-B1.patch) | 組B | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | `test:train_cli`：`nnue_resume_rejection_preserves_all_artifact_bytes` | 検出 |
| [GC11-B2](patches/GC11-B2.patch) | 組B | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | `test:pst_train`：`pst_resume_rejection_preserves_all_artifact_bytes` | 検出 |
| [GC11-B3](patches/GC11-B3.patch) | 組B | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | `test:fm_train`：`fm_resume_rejection_preserves_all_artifact_bytes` | 検出 |
| [GC11-B4](patches/GC11-B4.patch) | 組B | 設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。 | `test:joint_train`：`joint_resume_rejection_preserves_all_artifact_bytes` | 検出 |
| [GC11-B5](patches/GC11-B5.patch) | 組B | pstの保存設定から軌跡を決める`batch`のトップレベル欄を落とす。 | `lib`：`pst::record::tests::pst_resume_configuration_keeps_all_trajectory_fields` | 検出 |
| [GC11-B6](patches/GC11-B6.patch) | 組B | fmの保存設定から軌跡を決める`batch`のトップレベル欄を落とす。 | `lib`：`fm::record::tests::fm_resume_configuration_keeps_all_trajectory_fields` | 検出 |
| [GC11-B7](patches/GC11-B7.patch) | 組B | jointの保存設定から軌跡を決める`pst_lr`のトップレベル欄を落とす。 | `lib`：`joint::record::tests::joint_resume_configuration_keeps_all_trajectory_fields` | 検出 |
| [GC11-B8](patches/GC11-B8.patch) | 組B | 前処理欄が存在しない原因をinputs欠落として報告する。 | `lib`：`nn::checkpoint::tests::configuration_reports_which_required_field_is_missing` | 検出 |
| [GC11-ReviewB1](patches/GC11-ReviewB1.patch) | 追加の組B | PSTで `latest.npz` 内の設定照合を省く。 | `test:pst_train`：`continuous_two_epochs_equal_one_plus_resume_in_weights_moments_and_logs` | 検出 |
| [GC11-ReviewB2](patches/GC11-ReviewB2.patch) | 追加の組B | FMで `latest.npz` 内の設定照合を省く。 | `test:fm_train`：`continuous_and_resumed_training_match_weights_moments_losses_and_exports` | 検出 |
| [GC11-ReviewB3](patches/GC11-ReviewB3.patch) | 追加の組B | 同時学習で `latest.npz` 内の設定照合を省く。 | `test:joint_train`：`continuous_and_resumed_training_match_all_weights_states_losses_and_outputs` | 検出 |
| [GC11-ReviewB4](patches/GC11-ReviewB4.patch) | 追加の組B | FMの保存設定から `inputs.init` を落とす。 | `lib`：`fm::record::tests::fm_resume_configuration_keeps_all_trajectory_fields` | 検出 |
| [GC11-ReviewB5](patches/GC11-ReviewB5.patch) | 追加の組B | NNUEの保存設定から教師ファイルのパスだけを落とす。 | `lib`：`nnue::train::record::tests::nnue_resume_settings_include_bucket_count_and_exclude_budget` | 検出 |
| [GC12-A1](patches/GC12-A1.patch) | 組A | 尺度0を正として受理する。 | `lib`：`data::calibration::tests::calibration_rejects_invalid_scale_with_entry_number` | 検出 |
| [GC12-A2](patches/GC12-A2.patch) | 組A | 重複を余分な分類として報告する。 | `lib`：`data::calibration::tests::calibration_distinguishes_duplicate_missing_and_unexpected_classes` | 検出 |
| [GC12-A3](patches/GC12-A3.patch) | 組A | 教師分類の照合で探索予算を無視する。 | `lib`：`data::calibration::tests::calibration_matches_all_six_teacher_class_attributes` | 検出 |
| [GC12-A4](patches/GC12-A4.patch) | 組A | raw JSONの構文エラーをファイル形式識別子の不一致へ置き換える。 | `lib`：`data::calibration::tests::calibration_preserves_raw_json_decode_error` | 検出 |
| [GC12-B1](patches/GC12-B1.patch) | 組B | 校正エラーをPSTで包み直し、元の分類を失う。 | `test:calibration`：`pst_calibration_failure_keeps_cause_without_creating_output` | 検出 |
| [GC12-B2](patches/GC12-B2.patch) | 組B | 校正を検査する前に新規の出力先を作る。 | `test:calibration`：`pst_calibration_failure_keeps_cause_without_creating_output` | 検出 |
| [GC13-A1](patches/GC13-A1.patch) | 組A | 2つ目以降の入力のヘッダを検査しない。 | `lib`：`nnue::train::store::tests::rules_are_checked_for_every_teacher_including_the_second` | 検出 |
| [GC13-B1](patches/GC13-B1.patch) | 組B | 正規化した規則コードでなく入力された別名をsettingsへ保存する。 | `lib`：`nnue::train::record::tests::resume_configuration_normalizes_named_and_coded_rules` | 検出 |
| [GC13-B2](patches/GC13-B2.patch) | 組B | 学習入口が明示の規則でなくJCSAをstoreへ渡す。 | `test:train_cli`：`training_checks_teachers_against_explicit_nondefault_rules` | 検出 |
| [GC28-A1](patches/GC28-A1.patch) | 組A | ZIPのメンバー本文をCRC32と照合しない。 | `test:fm_train`：`fm_checkpoint_rejects_crc_corruption_and_another_model_kind` | 検出 |
| [GC28-A2](patches/GC28-A2.patch) | 組A | 空であっても作成済みの出力ディレクトリを拒否する。 | `test:fm_train`：`fm_training_accepts_existing_empty_output_directory` | 検出 |
| [GC28-B1](patches/GC28-B1.patch) | 組B | 新規出力先の拒否を非空から最新チェックポイントがある場合だけへ狭める。 | `test:fm_train`：`nonempty_output_without_checkpoint_is_rejected_and_untouched` | 検出 |
| [GC28-B2](patches/GC28-B2.patch) | 組B | 非空の出力先の拒否を返す直前に構成を書き換える。 | `test:fm_train`：`nonempty_output_without_checkpoint_is_rejected_and_untouched` | 検出 |
| [GC28-B3](patches/GC28-B3.patch) | 組B | チェックポイントのモデル種別の照合を省く。 | `lib`：`nn::checkpoint::tests::checkpoint_rejects_mismatched_model_kind_before_arrays` | 検出 |
| [GC29-A1](patches/GC29-A1.patch) | 組A | 教師尺度0を教師尺度エラーにせず、出力除数のエラーへ進める。 | `lib`：`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor` | 検出 |
| [GC29-A2](patches/GC29-A2.patch) | 組A | 丸めた除数の上限にi32の最大値を含めない。 | `lib`：`nnue::layerstack::tests::scales_validate_teacher_and_rounded_divisor` | 検出 |
| [GC29-B1](patches/GC29-B1.patch) | 組B | 学習コマンドで尺度の指定を省略できるようにする。 | `bin:minase-trainer`：`tests::layerstack_commands_parse_required_teacher_scale_in_process` | 検出 |
| [GC29-B2](patches/GC29-B2.patch) | 組B | check-equivalenceとbench-stepの尺度引数を誤った長い名前で登録する。 | `bin:minase-trainer`：`tests::layerstack_commands_parse_required_teacher_scale_in_process` | 検出 |
| [GC29-B3](patches/GC29-B3.patch) | 組B | 値域エラーの原因を表示するが終了コードを成功にする。 | `test:train_cli`：`invalid_teacher_scale_exits_before_reading_input` | 検出 |

## 同じ変異の検出結果の比較

検出結果が変わった変異はない。
