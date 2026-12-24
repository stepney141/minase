# 対局ハーネス、`match run`、`match report`、係数調整SPSAの候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、対局ハーネス、`match run`、`match report`、係数調整SPSAの範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の2つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`時点の値、「後」は処置適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| HN1 | 対局ハーネスのライブラリ（crates/minase/src/harness/） | 85→87 |
| HN2 | サブコマンドmatch run、match report、係数調整SPSAの実行器、およびmatch runの統合テスト | 124→127 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では2回に分けて適用したので、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の区分は次のように定める。「適用」は候補の全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたことを表す。「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が要るために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A HN1-01 | 補強または書き直し | `crates/minase/src/harness/records/convert.rs`の`unanswered_ponder_stop_does_not_change_the_recorded_result` | 適用 |
| A HN1-02 | 補強または書き直し | `crates/minase/src/harness/engine/tests.rs`の`ponder_stops_on_opponent_terminal_move_and_never_starts_after_terminal_move`、`both_engines_ponder_hit_and_stop_on_resignation` | 一部適用 |
| A HN1-03／B HN1-02 | 補強または書き直し | `crates/minase/src/harness/engine/tests.rs`の`ponder_start_send_failure_allows_normal_search_and_reports_closed_input`、`ponder_start_send_failure_allows_normal_search`、`bestmove_reports_crash_when_engine_has_closed_its_input` | 適用 |
| A HN1-04／B HN1-01 | 補強または書き直し | `crates/minase/src/harness/ponder_stats.rs`の`recorded_predictions_count_as_starts_and_hits_only_when_ponder_enabled`、`absent_and_illegal_predictions_do_not_count_as_starts`、`absent_illegal_and_terminal_predictions_do_not_count_as_starts` | 適用 |
| A HN1-05／B HN1-03 | 補強または書き直し | `crates/minase/src/harness/engine/tests.rs`の`cecp_undeclared_option_aborts_match_instead_of_forfeiting`、`cecp_initialization_rejects_undeclared_option_before_sending_it` | 適用 |
| A HN1-06 | 補強または書き直し | `crates/minase/src/harness/engine/cecp.rs`の`cecp_response_lines_are_interpreted_through_pong` | 適用 |
| A HN1-07／B HN1-05 | 補強または書き直し | `crates/minase/src/harness/engine/cecp.rs`の`cecp_initialization_sends_time_control_and_memory_before_pong`、`crates/minase/src/harness/engine/tests.rs`の`cecp_turn_sends_go_before_ping_and_reads_through_the_matching_pong` | 適用 |
| A HN1-08 | 補強または書き直し | `crates/minase/src/harness/engine/tests.rs`の`movetime_sends_go_to_the_engine_process` | 適用 |
| A HN1-09 | 補強または書き直し | `crates/minase/src/harness/engine/probe.rs`の`probe_does_not_initialize_after_invalid_options` | 残件 |
| A HN1-10 | 補強または書き直し | `crates/minase/src/harness/engine/probe.rs`の`usi_declaration_values_are_validated_by_type`、`usi_declaration_names_are_exact_and_unique`、`unusable_usi_declarations_reject_requested_values` | 残件 |
| A HN1-11／B HN1-04 | 補強または書き直し | `crates/minase/src/harness/engine/process/tests.rs`の`checksum_reporting_distinguishes_duplicate_and_invalid` | 適用 |
| A HN1-12 | 補強または書き直し | `crates/minase/src/harness/opening.rs`の`openings_stay_within_8_to_12_plies_and_vary_between_pairs` | 適用 |
| A HN1-13 | 補強または書き直し | `crates/minase/src/harness/limit.rs`の`search_limits_reject_malformed_inputs` | 適用 |
| A HN1-14／B HN1-06 | 補強または書き直し | `crates/minase/src/harness/engine/network_tests.rs`の`second_game_checksum_mismatch_aborts_the_pair` | 適用 |
| B HN1-07 | 統合 | `crates/minase/src/harness/game.rs`の`cutoff_records_both_engine_resources`、`illegal_move_records_both_engine_resources`、`missing_response_records_both_engine_resources`ほか1件 | 見送り |
| A HN2-01 | 補強または書き直し | `crates/minase/src/bin/minase/spsa_runner/tests.rs`の`command_engine_runs_resumes_and_sets_only_listed_parameters` | 適用 |
| A HN2-02／B HN2-01 | 補強または書き直し | `crates/minase/src/bin/minase/match_runner/summary.rs`の`completed_pairs_use_recorded_hypotheses_for_each_llr`、`completed_pairs_stop_at_the_boundary_of_the_recorded_hypotheses` | 一部適用 |
| B HN2-02 | 補強または書き直し | `crates/minase/src/bin/minase/match_report/report.rs`の`percentile_and_median_follow_fixed_rank_rules` | 適用 |
| A HN2-03／B HN2-03 | 補強または書き直し | `crates/minase/src/bin/minase/match_report/report.rs`の`report_recomputes_the_documented_metrics_from_pair_records`、`report_rejects_missing_pair_number_between_valid_records`、`report_rejects_pair_record_number_different_from_filename`ほか1件 | 一部適用 |
| A HN2-04 | 補強または書き直し | `crates/minase/src/bin/minase/match_runner/cli.rs`の`run_directory_operation_is_required_and_exclusive` | 適用 |
| A HN2-05 | 補強または書き直し | `crates/minase/tests/match_runner.rs`の`resume_uses_recorded_hypotheses_and_restores_command_defaults` | 適用 |
| A HN2-06 | 補強または書き直し | `crates/minase/tests/match_runner.rs`の`resume_records_only_invocations_that_execute_games` | 一部適用 |
| A HN2-07 | 補強または書き直し | `crates/minase/src/bin/minase/match_runner/storage.rs`の`resume_validates_invocation_history_before_writing`、`crates/minase/tests/match_runner.rs`の`resume_rejects_changed_engine_conditions_without_writes` | 適用 |
| A HN2-08 | 補強または書き直し | `crates/minase/src/bin/minase/spsa_runner/tests.rs`の`candidate_scores_drive_signed_updates_and_discard_whole_pairs`、`runner_accumulates_failure_counts` | 適用 |
| A HN2-09 | 補強または書き直し | `crates/minase/src/bin/minase/match_runner/scheduler.rs`の`decision_stop_discards_an_unfinished_worker_result`、`crates/minase/src/bin/minase/spsa_runner/tests.rs`の`resume_reissues_only_missing_iterations_at_all_three_crash_boundaries` | 適用 |
| A HN2-10 | 補強または書き直し | `crates/minase/src/bin/minase/spsa_runner/tests.rs`の`apply_rejects_empty_and_truncated_sessions_before_chain_validation` | 適用 |
| A HN2-11 | 補強または書き直し | `crates/minase/src/bin/minase/match_report/report.rs`の`report_rejects_mixed_machines_across_invocations`、`comparison_rejects_reports_from_different_measurement_machines`、`report_rejects_movetime_and_fixed_limits` | 一部適用 |
| A HN2-12 | 補強または書き直し | `crates/minase/src/bin/minase/spsa_runner/cli.rs`の`fixed_options_reject_duplicate_and_tuning_names_regardless_of_case` | 適用 |
| A HN2-13／B HN2-05 | 削除 | `crates/minase/src/bin/minase/spsa_runner/engine.rs`の`restored_commit_identity_does_not_require_the_same_binary_digest` | 適用 |
| B HN2-04 | 統合 | `crates/minase/src/bin/minase/spsa_runner/cli.rs`の`resume_conflicts_with_a_fixed_option_override`、`crates/minase/src/bin/minase/spsa_runner/tests.rs`の`resume_cli_accepts_only_the_run_directory` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いの一覧である。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| HN-G01 | HN1 | 破棄ペアに含まれる反則の算入。一方が手数上限、他方が反則負けのとき、得点分類と保存記録の`category`はともに`None`だが、異常件数には計上されることを確かめる。 | `crates/minase/src/harness/failure.rs:3-7`、`pair.rs:230-260` | 層1 | A |
| HN-G02 | HN1 | 停止要求による未確定の対局の破棄。思考前と応答受信直後の停止要求で対局記録を返さないこと、および実行中の先読みが残っていればその先読みを停止することを確かめる。 | `crates/minase/src/harness/game.rs:68-74,207-209,253-255` | 層1 | A |
| HN-G03 | HN1 | 起動・握手の異常と測定条件違反の区別。候補・基準の起動失敗や通信切断は相手の勝ち、ネットの不一致は測定中止とする。後者の代表例はあるが、前者について候補側・基準側それぞれの敗者と異常分類を確かめる検査がない。 | `docs/guides/sprt.md:286-291`、`crates/minase/src/harness/game.rs:110-159` | 層2 | A |
| HN-G04 | HN1 | 時間制御で秒読みを使い切った後の加算。消費が基本時間を超えても秒読み以内なら、基本時間を0で飽和させてから加算することを、既知の時間で確かめる。 | `crates/minase/src/harness/clock.rs:29-40` | 層1 | A |
| HN-G05 | HN1 | CECPで2手目以降に送る差分。同じ接続で2回以上思考し、自分が返した着手を送り直さず、相手の新しい着手だけを送ることを、台本で受信列を検査して確かめる。 | `crates/minase/src/harness/engine/cecp.rs:10-14,55-69` | 層1 | A |
| HN-G06 | HN1 | CECPの`@@@@`（HaChuのじっと）を審判層で合法手に対応付ける経路。正準じっとが複数ある場合の選択、1つもなければ`IllegalMove`にすること、居喰い`mid.is_some() && from == to`を`canonical_jitto`に混ぜないこと、盤上の非合法CECP着手の拒否を、`validate_bestmove`の`Protocol::Cecp`分岐に局面を与えて確かめる。 | `docs/research/hachu.md:79-81`、`crates/minase/src/harness/referee.rs:14-35`、`crates/minase/src/harness/engine/cecp.rs:15-16` | 層1 | A、B |
| HN-G07 | HN1 | 保存された先読みの再集計で、終局する予想と実着手による終局を区別すること。合法だが終局する予想は不正な予想にも先読みの開始にも数えず、実着手で終局して次の手番が来なければ的中に数えない。 | `docs/plans/archived/ponder.md:187-201,218-224`、`crates/minase/src/harness/ponder_stats.rs:53-66` | 層1 | A |
| HN-G08 | HN1 | USI評価値の上下界と視点の記録。`lowerbound`や`upperbound`に応じた`ScoreBound::Lower`・`Upper`の記録、両方を含む不正行を受信したときに直前の評価値を保つこと、および後手の視点での保存を、受信列と保存された評価欄で確かめる（既存テストは`Exact`のみ）。 | `crates/minase/src/harness/engine/usi.rs:58-79`、`records/mod.rs:19-26,147-155` | 層1 | A、B |
| HN-G09 | HN1 | コミット指定で資源の宣言が片方だけ欠ける場合。`Threads`だけ、または`USI_Hash`だけが欠けるそれぞれの場合に`InvalidData`となり、初期化に進まないことを、宣言照合で確かめる。実プロセスを使うテストでは代表例にとどめる。 | `crates/minase/src/harness/engine/probe.rs:78-91`、`docs/guides/sprt.md` | 層1 | A、B |
| HN-G10 | HN1 | 実行ディレクトリの既存ロックファイルの内容を保つこと。既存ファイルを切り詰めず、解放後にも残し、再取得できることを、一意な実ファイルで確かめる。 | `crates/minase/src/harness/storage.rs:5-9,31-45`、`docs/guides/testing-minase-rules.md:54` | 層2 | A |
| HN-G11 | HN1 | コミットキャッシュの検査和不一致・欠損時の非命中判定と`feature`名の入力検証。`minase.sha256`と実行ファイルのSHA-256が一致するときだけキャッシュ命中とし、`feature`引数の文字種を検査する（既存テストは一致する検査和の命中経路のみ）。 | `crates/minase/src/harness/commit.rs:51-63, 83-125`、`docs/adr/compare-commits-as-separate-engine-processes-and-pin-networks-by-checksum.md` | 層1 | B |
| HN-G12 | HN1 | CECPで着手行の後に`Illegal move`が届いた場合の`RejectedMove`優先と、USIで不正な`info string stop`/`info time`行が届いた場合の`bestmove`を失敗とする処理経路（`observe_usi_search_data`のエラーで思考を`Crash`とすること）。 | `crates/minase/src/harness/engine/cecp.rs:18`、`crates/minase/src/harness/engine/think.rs:69-80` | 層1 | B |
| HN-G13 | HN1 | 再開時の`restore_player_spec`における`StoredProtocol::Cecp`の復元。`StoredProtocol::Cecp`を`PlayerKind::Cecp`へ戻すこと（既存は`Commit`・`Random`・USIの`Command`のみ）。 | `crates/minase/src/harness/resume.rs:66-102,111`、`docs/guides/sprt-reference.md`、`tests/match_runner.rs` | 層1 | B |
| HN-G14 | HN1 | 対局開始前の`max_ply`打ち切り（起動前の`Cutoff`）、候補側・基準側それぞれの起動失敗時の反則負け裁定と起動済み側の資源記録、停止フラグ`stop == true`で`None`を返す経路。 | `crates/minase/src/harness/game.rs:58-63, 95-172`、`pair.rs:112, 134` | 層1 | B |
| HN-G15 | HN1 | 再開時にrunnerまたは測定機の変更を通知する`notify_invocation_change`の論理和条件。runnerとCPUの片方だけの変更でも通知が出ること（既存は両方同時に変える1例のみで、`\|\|`から`&&`への誤りを検出できない）。 | `crates/minase/src/harness/environment.rs:146-158`、`docs/guides/sprt-reference.md`、`tests/match_runner.rs:674-675` | 層1 | B |
| HN-G16 | HN2 | SPSA再開時の不正な保存設定の拒否。反復記録のないセッションの再開にも適用し、`Store::resume`に同時対局数0、ペア数0、不正な係数範囲、計数の桁あふれを与え、起動履歴の不変も確認する。 | `crates/minase/src/bin/minase/spsa_runner/model.rs:48-85`、`params.rs:211-234` | 層1 | A |
| HN-G17 | HN2 | 保存棋譜の終局と反則の矛盾の拒否。`completed_pair_from_record`で、投了者の反転、終局後の余分な手、裁定勝者の反転、手番と評価値の視点の不一致を個別に検査する。 | `crates/minase/src/bin/minase/match_runner/replay.rs:74-79,162-260`、`docs/rules/chu-shogi.md:323-335,417-422` | 層1 | A |
| HN-G18 | HN2 | SPSAの異常局が更新の符号に与える影響。θ+側の反則負けを含む非対称ペア、θ−側の反則負け、打ち切りと反則が同居するペアで、得点差、更新方向、異常数を同時に確認する。 | `docs/guides/spsa.md:104-106`、`docs/adr/play-theta-plus-against-theta-minus-in-eight-pair-iterations.md` | 層1 | A |
| HN-G19 | HN2 | GSPRTの境界（停止境界ペア）到達後、既に保存・完了済みの後続ペアを統計へ入れないこと。後続ペアが先に完了した状態で境界に到達し、取り込みが止まること、判定が並列度や再開有無に依存しないことを確かめる。層2には再開時の代表例を置く。 | `docs/guides/sprt.md:343-345`、`docs/guides/sprt-reference.md:384-386`、`crates/minase/src/bin/minase/match_runner/scheduler.rs:171,181-186`、`match_runner/mod.rs:212-228` | 層1、層2 | A、B |
| HN-G20 | HN2 | 固定局数Eloで目標数に満たない連続記録の集計拒否。`report`に、最終起動の目標数より末尾が1件少ない実行ディレクトリを、残るペアだけでも分散が正になるよう与える。 | `docs/guides/sprt-reference.md:201`、`crates/minase/src/bin/minase/match_runner/storage.rs:26-30` | 層1 | A |
| HN-G21 | HN2 | 実行中（`invocation_active`）、中断済み（`interrupted`）、累計実行時間0の記録に対する`minase match report`の集計拒否。`invocation_active`と`interrupted`は片方ずつ真にし、累計実行時間0は別の入力にする。層2には排他ロックを保持して別プロセスの`match report`が拒否される代表例を置く。 | `docs/guides/sprt-reference.md:210,218-221,261`、`crates/minase/src/bin/minase/match_report/report.rs:160,171-177,251-263` | 層1、層2 | A、B |
| HN-G22 | HN2 | 破棄ペアの費用と異常数の計上。一方だけが打ち切りのペアと両局が打ち切りのペアを混ぜ、破棄ペア数、打ち切り局数、全局のCPU総時間、有効ペアあたりの費用を区別する。 | `crates/minase/src/bin/minase/match_report/report.rs:24-27,38-41,54-57` | 層1 | A |
| HN-G23 | HN2 | SPSA更新連鎖の個別の破損。`validate_chain`に、符号、整数係数の範囲、次元、ペア通し番号、異常局記録、反復集計、保存θの1ビットだけをそれぞれ変えた入力を与える。 | `crates/minase/src/bin/minase/spsa_runner/storage.rs:203-208` | 層1 | A |
| HN-G24 | HN2 | SPSAの対局開始時のネット変更。事前起動だけは記録値を返し、対局開始時に異なる値を返す台本で、反則負けとして更新されず既存反復が保たれることを確認する（現在の実エンジン試験は再開時の事前照合まで）。 | `docs/adr/record-and-verify-the-network-checksum-reported-by-match-and-spsa-engines.md:21-25`、`docs/guides/spsa.md:134` | 層2 | A |
| HN-G25 | HN2 | SPSAの係数ファイルの空入力と数値境界。`parse_parameters`と`declarations`に、コメントのみ、整数の桁あふれ、開始値が上限の直上、負の利得、重複するエンジン宣言を与える。 | `crates/minase/src/bin/minase/spsa_runner/params.rs:5-12`、`docs/guides/testing-minase-rules.md:50` | 層1 | A |
| HN-G26 | HN2 | `minase match report`が排他ロック保持中（実行中）の実行ディレクトリを`WouldBlock`で拒否すること。 | `docs/guides/sprt-reference.md:173, 261`、`crates/minase/src/bin/minase/match_report/report.rs:157, 171-180` | 層1 | B |
| HN-G27 | HN2 | `minase match report`における手数上限打ち切り（`Cutoff`）の破棄集計と、有効ペア0・総CPU時間0・ペア得点分散0の拒否（フィクスチャに`Cutoff`が0件で、退化標本の拒否テストもない）。 | `docs/guides/sprt.md:301`、`crates/minase/src/bin/minase/match_report/report.rs:25-27, 37-40, 51, 160-161` | 層1 | B |
| HN-G28 | HN2 | `minase match report`（単体および`--compare-to`併用）の正常系JSON出力。CLIの出力構造`{"run": ..., "comparison_to_current": ...}`を代表1件で検証する。 | `docs/guides/sprt-reference.md:250-285`、`crates/minase/src/bin/minase/match_report/mod.rs:24-49` | 層1、層2 | B |
| HN-G29 | HN2 | `minase spsa params`サブコマンドによるエンジンの`Tune_`宣言からの係数ファイル生成と、通常ビルド（宣言なし）の拒否。`Command::Params`の実行経路を通す。 | `docs/guides/spsa.md:29-56`、`crates/minase/src/bin/minase/spsa_runner/mod.rs:36-42` | 層1 | B |
| HN-G30 | HN2 | SPSAの連鎖検証（`validate_chain`）における反則件数・`abnormal_games`不整合、保存整数の範囲外、反復合計`d`不一致の拒否（これら4分岐のテストがない）。 | `docs/guides/spsa.md:148-151, 224`、`crates/minase/src/bin/minase/spsa_runner/storage.rs:205-305`（236-294） | 層1 | B |
| HN-G31 | HN2 | `match_report::compare`における基準側（`current`）の主指標が欠測（`None`）の場合の拒否（候補側が欠測する場合しか検査していない）。 | `docs/guides/sprt-reference.md:262, 276-285`、`crates/minase/src/bin/minase/match_report/compare.rs:16, 37-42, 49-54` | 層1 | B |
