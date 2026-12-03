# 棋譜と測定記録の生成と再開の変異検査

対象コミットは `6fc879561133aad616128ef226afe5749b2b34a8`。
棋譜の生成、測定記録の再開、Lishogiの選別に関する11候補に、組A、組B、および追加の組Bを当てる。
組Aは基点のテストで検出した変異、組Bは変更後のテストが検出すべき変異である。
追加の組Bは、同じ設定が受理されることや拒否時に既存の記録が変わらないことなど、受け渡しと保存の検査を補う。

## 実行コマンドと判定

リポジトリの根から、表の差分を1件ずつ `git apply --check` と `git apply` で適用する。
Rustの担当テストは、ターゲット指定を `--lib`、`--bin minase`、`--test match_runner`、`--test lishogi_validation` のいずれかに置き換えて実行する。
Pythonの担当テストは `scripts/lishogi` で実行する。

```bash
unset XDG_CACHE_HOME RUSTUP_TOOLCHAIN
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3 PYTHONDONTWRITEBYTECODE=1
nice -n 10 cargo test --locked -p minase \
  --config profile.dev.package.minase.opt-level=0 \
  --config profile.dev.package.minase.debug=0 \
  --bin minase -- --exact --test-threads=3 \
  selfplay_gen::output::tests::config_differences_report_every_changed_field
(cd scripts/lishogi && nice -n 10 python3 -B -m unittest -v \
  test_select_validation_games.SelectionDecisionTests.test_exclusion_uses_inclusive_minimum_rating_and_plies)
```

86件すべての差分を対象コミットへそのまま適用できた。
変異を当てない対照では、担当テスト53件すべてが通過した。
変異を適用した実行で、指定したテスト名の失敗が出た場合だけを検出とした。
コンパイル失敗やテスト名の不一致は検出に含めない。
各変異を `git apply -R` で戻し、その回の `git status --short` が空であることを確かめた。

| 組 | 検出 | 生存 | 差分のレビューで判定 | 適用不可 | 未判定 |
|---|---:|---:|---:|---:|---:|
| 組A | 42 | 0 | 0 | 0 | 0 |
| 組B | 24 | 0 | 0 | 0 | 0 |
| 追加の組B | 20 | 0 | 0 | 0 | 0 |

## 変異ごとの結果

| 変異 | 組 | 置き換え | 担当テストの完全名 | 結果 |
|---|---|---|---|---|
| [GH17-A1](patches/GH17-A1.patch) | 組A | 開始局面一覧の検査和の不一致を比較から除く。 | `selfplay_gen::output::tests::config_differences_report_every_changed_field` | 検出 |
| [GH17-A2](patches/GH17-A2.patch) | 組A | ネットの検査和の不一致を比較から除く。 | `selfplay_gen::output::tests::resume_rejects_changed_network_digest_without_writing` | 検出 |
| [GH17-A3](patches/GH17-A3.patch) | 組A | 保存・現在のいずれかがdirtyなら検査する代わりに、両方がdirtyのときだけ検査する。 | `selfplay_gen::output::tests::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 検出 |
| [GH17-A4](patches/GH17-A4.patch) | 組A | 確定塊がないdirty再開で、現在のconfigへの書き直しを省く。 | `selfplay_gen::output::tests::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 検出 |
| [GH17-B1](patches/GH17-B1.patch) | 組B | 確定塊があるdirty再開で、エラーを返す前に既存configを書き換える。 | `selfplay_gen::output::tests::resume_rejects_dirty_committed_chunks_and_rewrites_empty_output` | 検出 |
| [GH18-A1](patches/GH18-A1.patch) | 組A | 塊をファイル番号の昇順で連結する代わりに、降順で連結する。 | `selfplay_gen::output::tests::fixed_chunks_match_single_writer_bytes_including_empty_and_short_chunks` | 検出 |
| [GH18-A2](patches/GH18-A2.patch) | 組A | 欠番だけを生成するための確定塊の除外を外す。 | `selfplay_gen::output::tests::resume_regenerates_only_the_missing_chunk` | 検出 |
| [GH18-A3](patches/GH18-A3.patch) | 組A | 塊の範囲の上限を含め、次の塊の初局を現在の塊でも受理する。 | `selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors` | 検出 |
| [GH18-A4](patches/GH18-A4.patch) | 組A | 塊の記録数が不足していても受理する。 | `selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors` | 検出 |
| [GH18-A5](patches/GH18-A5.patch) | 組A | 塊のヘッダが生成条件と一致するか確かめない。 | `selfplay_gen::output::tests::reassembly_rejects_header_range_and_count_errors` | 検出 |
| [GH18-B1](patches/GH18-B1.patch) | 組B | 並列再開では、絶対対局番号の代わりに欠番内の作業番号で開始局面を選ぶ。 | `selfplay_gen::output::tests::real_workers_reproduce_missing_chunk_across_parallelism` | 検出 |
| [GH19-A1](patches/GH19-A1.patch) | 組A | 全ファイルではなく先頭4バイトだけをSHA-256の入力にする。 | `eval::nnue::network::tests::format::roundtrips_and_dispatch_for_both_structures` | 検出 |
| [GH19-A2](patches/GH19-A2.patch) | 組A | LayerStackの版をSimpleの復号器へ送る。 | `eval::nnue::network::tests::format::roundtrips_and_dispatch_for_both_structures` | 検出 |
| [GH19-B1](patches/GH19-B1.patch) | 組B | ロード時に求めたネットの検査和を生成条件へ渡さず、全ゼロを渡す。 | `selfplay_gen::generate::tests::generation_carries_external_digest_into_config_and_header` | 検出 |
| [GH19-B2](patches/GH19-B2.patch) | 組B | configでは正しい検査和を保つが、MNSDヘッダだけ全ゼロにする。 | `selfplay_gen::generate::tests::generation_carries_external_digest_into_config_and_header` | 検出 |
| [GH20-A1](patches/GH20-A1.patch) | 組A | 開始局面の不一致を比較から除く。 | `zero_selfplay::output::tests::resume_rejects_changed_or_missing_start_position_without_writes` | 検出 |
| [GH20-A2](patches/GH20-A2.patch) | 組A | 開始局面の必須欄がない場合に、要求された開始局面を補って読み込む。 | `zero_selfplay::output::tests::resume_rejects_changed_or_missing_start_position_without_writes` | 検出 |
| [GH20-B1](patches/GH20-B1.patch) | 組B | 確定塊を集計するとき、開始局面をconfigからsummaryへ渡さず初期配置に固定する。 | `zero_selfplay::output::tests::saved_start_position_matches_cli_spelling_in_config_and_summary` | 検出 |
| [GH20-B2](patches/GH20-B2.patch) | 組B | configの規則は変えず、MNSDヘッダへJCSAの規則を渡す。 | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 検出 |
| [GH20-B3](patches/GH20-B3.patch) | 組B | 設定の不一致を拒否する前に、要求された設定でconfigを書き換える。 | `zero_selfplay::output::tests::resume_rejects_changed_or_missing_start_position_without_writes` | 検出 |
| [GH21-A1](patches/GH21-A1.patch) | 組A | 校正局の周期を1、11、21から10、20へずらす。 | `zero_selfplay::game::tests::resignation_calibration_is_selected_by_game_number` | 検出 |
| [GH21-A2](patches/GH21-A2.patch) | 組A | 10手に達した直後はまだ投了しない境界に変える。 | `zero_selfplay::game::tests::resignation_obeys_ply_threshold_and_approximation_boundaries` | 検出 |
| [GH21-A3](patches/GH21-A3.patch) | 組A | 評価値と閾値が同じときも投了する。 | `zero_selfplay::game::tests::resignation_obeys_ply_threshold_and_approximation_boundaries` | 検出 |
| [GH21-A4](patches/GH21-A4.patch) | 組A | 校正で色ごとの最小値ではなく最大値を保存する。 | `zero_selfplay::game::tests::calibration_uses_each_sides_minimum_including_the_first_ten_positions` | 検出 |
| [GH21-A5](patches/GH21-A5.patch) | 組A | 塊の件数は足すが、校正局の記録を全体集計へ渡さない。 | `zero_selfplay::output::tests::calibration_and_regular_chunk_counts_are_combined` | 検出 |
| [GH21-B1](patches/GH21-B1.patch) | 組B | 投了時のエントリにも探索で選んだ着手を書き込む。 | `zero_selfplay::game::tests::generated_resignation_does_not_record_a_played_move` | 検出 |
| [GH21-B2](patches/GH21-B2.patch) | 組B | 投了ではない終局から着手も探索値もない終端エントリを落とす。 | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 検出 |
| [GH23-A1](patches/GH23-A1.patch) | 組A | initialSfenが存在する行の拒否を省略する。 | `lishogi_import::validation::tests::input_contract_reports_the_specific_field_and_line` | 検出 |
| [GH23-A2](patches/GH23-A2.patch) | 組A | 不明な終局理由をStatusとして拒否せず、Winnerに分類する。 | `lishogi_import::validation::tests::input_contract_reports_the_specific_field_and_line` | 検出 |
| [GH23-A3](patches/GH23-A3.patch) | 組A | 投了以外の終局は勝者と理由を照合する代わりに、終局していれば受理する。 | `lishogi_import::validation::tests::replayed_result_matches_winner_reason_and_resignation` | 検出 |
| [GH23-A4](patches/GH23-A4.patch) | 組A | 重複IDを検出しても拒否せず、2行目を続けて処理する。 | `lishogi_import::validation::tests::duplicate_id_in_two_rows_reports_the_second_line` | 検出 |
| [GH23-A5](patches/GH23-A5.patch) | 組A | 勝者の欠落または不正値をWinnerではなくStatusに分類する。 | `lishogi_import::validation::tests::input_contract_reports_the_specific_field_and_line` | 検出 |
| [GH23-B1](patches/GH23-B1.patch) | 組B | 受理した件数から連番を作る代わりに、入力行番号を使って除外後に欠番を作る。 | `two_accepted_games_keep_order_and_have_no_gap_after_exclusion` | 検出 |
| [GH23-B2](patches/GH23-B2.patch) | 組B | 終局を越えて残った手を専用の理由に分類せず、違法手として報告する。 | `actual_replay_distinguishes_illegal_moves_from_moves_after_game_end` | 検出 |
| [GH23-B3](patches/GH23-B3.patch) | 組B | 入力拒否または報告失敗後に作成済みMNSDを削除しない。 | `invalid_input_contract_reports_line_and_removes_output` | 検出 |
| [GH24-A1](patches/GH24-A1.patch) | 組A | parameters!呼び出しの個数の上限を外し、複数あれば最初の表を採る。 | `spsa_runner::apply::tests::table_requires_exactly_one_complete_invocation` | 検出 |
| [GH24-A2](patches/GH24-A2.patch) | 組A | 同じ係数名が再出現しても拒否しない。 | `spsa_runner::apply::tests::table_rejects_duplicate_parameter_names` | 検出 |
| [GH24-A3](patches/GH24-A3.patch) | 組A | 宣言の終端のセミコロンより後ろにコメントがあっても無視して受理する。 | `spsa_runner::apply::tests::invalid_table_lines_report_their_line_and_text` | 検出 |
| [GH24-A4](patches/GH24-A4.patch) | 組A | 表とセッションの下限が等しいときも範囲不一致とする。 | `spsa_runner::apply::tests::table_bounds_may_equal_or_contain_session_bounds` | 検出 |
| [GH24-A5](patches/GH24-A5.patch) | 組A | 開始値の比較に整数へ丸めたセッションの値を使い、小数の不一致を見落とす。 | `spsa_runner::apply::tests::table_start_matches_session_before_rounding` | 検出 |
| [GH24-B1](patches/GH24-B1.patch) | 組B | 表の拒否を返すが、その前にソースの末尾の空白と改行を除いて書き戻す。 | `spsa_runner::tests::rejected_table_leaves_source_bytes_unchanged` | 検出 |
| [GH24-B2](patches/GH24-B2.patch) | 組B | 既存の一時ファイルとの衝突を拒否する代わりに、そのファイルを切り詰めて書く。 | `spsa_runner::tests::apply_preserves_source_and_existing_temporary_file_on_write_failure` | 検出 |
| [GH25-A1](patches/GH25-A1.patch) | 組A | コミット指定でも、開始時とは異なる実体のSHAなら同一のコミットを拒否する。 | `spsa_runner::engine::tests::restored_commit_identity_does_not_require_the_same_binary_digest` | 検出 |
| [GH25-A2](patches/GH25-A2.patch) | 組A | コミットの実体を照合するとき、起動引数を比較しない。 | `spsa_runner::tests::resume_commit_identity_includes_hash_arguments_and_working_directory` | 検出 |
| [GH25-A3](patches/GH25-A3.patch) | 組A | 開始時のSHAではなく保存したコミット識別子のSHAと照合し、通知するかを決める。 | `spsa_runner::engine::tests::rebuilt_commit_notice_depends_on_session_start_digest` | 検出 |
| [GH25-B1](patches/GH25-B1.patch) | 組B | 開始時のSHAが一致していても、保存した識別子内のSHAだけが異なれば通知する。 | `spsa_runner::engine::tests::rebuilt_commit_notice_depends_on_session_start_digest` | 検出 |
| [GH25-B2](patches/GH25-B2.patch) | 組B | 再ビルドを受理するが、実復元から通知を出さない。 | `spsa_runner::tests::cached_rebuilt_commit_emits_notice_on_stderr` | 検出 |
| [GH26-A1](patches/GH26-A1.patch) | 組A | 保存済み記録を再生するとき先頭の確定ペアを集計から外す。 | `match_runner::replay::tests::ponder_summary_includes_pre_resume_pairs` | 検出 |
| [GH26-A2](patches/GH26-A2.patch) | 組A | 度数と保存済み仮説を使う代わりに、仮説を0と10に固定する。 | `match_runner::summary::tests::completed_pairs_use_recorded_hypotheses_for_each_llr` | 検出 |
| [GH26-A3](patches/GH26-A3.patch) | 組A | 実行する対局がない場合でも、再開の履歴の記録を始める。 | `resume_records_only_invocations_that_execute_games` | 検出 |
| [GH26-B1](patches/GH26-B1.patch) | 組B | 保存済みの予想手を数えるが的中を加算しない。 | `match_runner::replay::tests::ponder_summary_includes_pre_resume_pairs` | 検出 |
| [GH26-B2](patches/GH26-B2.patch) | 組B | 取り込み後のGSPRTの中間行を出さず、最終集計だけ出す。 | `non_default_hypotheses_reach_manifest_and_statistics_output` | 検出 |
| [GH26-B3](patches/GH26-B3.patch) | 組B | コマンドから渡された仮説をmanifestで既定値0と10に戻す。 | `non_default_hypotheses_reach_manifest_and_statistics_output` | 検出 |
| [GH27-A1](patches/GH27-A1.patch) | 組A | 再開側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。 | `match_runner::storage::tests::resume_rejects_old_versions_before_decoding_new_fields_without_writes` | 検出 |
| [GH27-A2](patches/GH27-A2.patch) | 組A | 報告側は版7を現行版同様に扱い、新しい欄を調べる前に拒否しない。 | `match_report::report::tests::report_rejects_old_versions_before_decoding_new_fields` | 検出 |
| [GH27-A3](patches/GH27-A3.patch) | 組A | 現行版で候補のoptionsが欠けていれば、空の配列を補う。 | `match_runner::storage::tests::resume_rejects_missing_required_engine_fields` | 検出 |
| [GH27-A4](patches/GH27-A4.patch) | 組A | 現行版で基準のnetwork_sha256が欠けていれば、nullを補う。 | `match_report::report::tests::report_rejects_missing_required_engine_fields` | 検出 |
| [GH27-B1](patches/GH27-B1.patch) | 組B | 旧版を拒否するが、拒否前にsummary.jsonを空にする。 | `resume_cli_rejects_invalid_manifest_without_writes` | 検出 |
| [GH27-B2](patches/GH27-B2.patch) | 組B | 報告が旧版を拒否するが、拒否前にsummary.jsonを空にする。 | `report_cli_rejects_invalid_manifest_without_writes` | 検出 |
| [GC24-A1](patches/GC24-A1.patch) | 組A | 1600点ちょうどを合格から除く。 | `test_select_validation_games.SelectionDecisionTests.test_exclusion_uses_inclusive_minimum_rating_and_plies` | 検出 |
| [GC24-A2](patches/GC24-A2.patch) | 組A | 40手ちょうどを合格から除く。 | `test_select_validation_games.SelectionDecisionTests.test_exclusion_uses_inclusive_minimum_rating_and_plies` | 検出 |
| [GC24-A3](patches/GC24-A3.patch) | 組A | AIと匿名が同時に当てはまる場合に、匿名を先に報告する。 | `test_select_validation_games.SelectionDecisionTests.test_exclusion_preserves_first_reason_and_null_precedence` | 検出 |
| [GC24-A4](patches/GC24-A4.patch) | 組A | i32の最大値を範囲外とする。 | `test_select_validation_games.SelectionDecisionTests.test_i32_rating_boundaries_are_valid_input` | 検出 |
| [GC24-B1](patches/GC24-B1.patch) | 組B | 各行を選別するとき、その行までに判明したBOTだけを使う。 | `test_select_validation_games.SelectionTests.test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 検出 |
| [GC24-B2](patches/GC24-B2.patch) | 組B | 採用した行の原文を保存せず、JSONに再符号化して保存する。 | `test_select_validation_games.SelectionTests.test_original_bytes_sorted_output_and_every_report_field` | 検出 |
| [GC24-B3](patches/GC24-B3.patch) | 組B | 選別結果の出力先が既にあれば、拒否する前に中身を消す。 | `test_select_validation_games.SelectionTests.test_existing_output_or_report_is_unchanged` | 検出 |
| [GH17-B2](patches/GH17-B2.patch) | 追加の組B | 開始局面一覧の検査和の有無だけを比較する。 | `selfplay_gen::output::tests::config_differences_report_every_changed_field` | 検出 |
| [GH18-B2](patches/GH18-B2.patch) | 追加の組B | 塊の先頭の対局番号で開始局面を選ぶ。 | `selfplay_gen::output::tests::real_workers_reproduce_missing_chunk_across_parallelism` | 検出 |
| [GH20-B4](patches/GH20-B4.patch) | 追加の組B | 生成の入口で設定を照合する前に既存の集計を消す。 | `zero_selfplay::output::tests::resume_rejects_changed_or_missing_start_position_without_writes` | 検出 |
| [GH21-B3](patches/GH21-B3.patch) | 追加の組B | 校正値を各色の最初の探索からしか取り込まない。 | `zero_selfplay::tests::generated_calibration_continues_then_records_a_terminal_entry` | 検出 |
| [GH21-B4](patches/GH21-B4.patch) | 追加の組B | 投了を含む塊を `.resigned.mnsd` にも書く。 | `zero_selfplay::tests::resume_regenerates_only_missing_chunk_deterministically_across_parallelism` | 検出 |
| [GH23-B4](patches/GH23-B4.patch) | 追加の組B | 再生した結果の照合が返した除外を無視する。 | `two_accepted_games_keep_order_and_have_no_gap_after_exclusion` | 検出 |
| [GH24-B3](patches/GH24-B3.patch) | 追加の組B | 適用の入口が開始値不一致を別のエラー型に置き換える。 | `spsa_runner::tests::rejected_table_leaves_source_bytes_unchanged` | 検出 |
| [GH25-B3](patches/GH25-B3.patch) | 追加の組B | 復元の呼び出し元が通知不要という判定を無視していつも通知する。 | `spsa_runner::tests::cached_rebuilt_commit_emits_notice_on_stderr` | 検出 |
| [GH26-B4](patches/GH26-B4.patch) | 追加の組B | 先読みの再集計が最初の保存ペアだけを取り込む。 | `resume_reports_ponder_counts_from_both_saved_pairs` | 検出 |
| [GH26-B5](patches/GH26-B5.patch) | 追加の組B | 先読み件数を保存ペアごとに初期化する。 | `resume_reports_ponder_counts_from_both_saved_pairs` | 検出 |
| [GH26-B6](patches/GH26-B6.patch) | 追加の組B | 先読み集計の対象数に1を渡す。 | `resume_reports_ponder_counts_from_both_saved_pairs` | 検出 |
| [GH26-B7](patches/GH26-B7.patch) | 追加の組B | 中間行と最終集計の対数尤度比に同じ誤差を加える。 | `non_default_hypotheses_reach_manifest_and_statistics_output` | 検出 |
| [GH26-B8](patches/GH26-B8.patch) | 追加の組B | 2ペア目以降の中間行を出さない。 | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | 検出 |
| [GH27-B3](patches/GH27-B3.patch) | 追加の組B | 現行版の欄の復号に失敗すると、再開側が集計を消す。 | `match_runner::storage::tests::resume_rejects_missing_required_engine_fields` | 検出 |
| [GH27-B4](patches/GH27-B4.patch) | 追加の組B | 現行版の欄の復号に失敗すると、報告側が集計を消す。 | `match_report::report::tests::report_rejects_missing_required_engine_fields` | 検出 |
| [GC24-B4](patches/GC24-B4.patch) | 追加の組B | 後手のBot称号しか収集しない。 | `test_select_validation_games.SelectionTests.test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 検出 |
| [GC24-B5](patches/GC24-B5.patch) | 追加の組B | BotのIDを逆順で保存する。 | `test_select_validation_games.SelectionTests.test_cli_reports_first_reason_and_detects_bots_from_later_rows` | 検出 |
| [GC24-B6](patches/GC24-B6.patch) | 追加の組B | 匿名よりBotの除外理由を優先する。 | `test_select_validation_games.SelectionDecisionTests.test_exclusion_preserves_first_reason_and_null_precedence` | 検出 |
| [GC24-B7](patches/GC24-B7.patch) | 追加の組B | i32最小値をレーティング条件で採用する。 | `test_select_validation_games.SelectionDecisionTests.test_i32_rating_boundaries_are_valid_input` | 検出 |
| [GC24-B8](patches/GC24-B8.patch) | 追加の組B | i32最大値をレーティング条件で除外する。 | `test_select_validation_games.SelectionDecisionTests.test_i32_rating_boundaries_are_valid_input` | 検出 |
