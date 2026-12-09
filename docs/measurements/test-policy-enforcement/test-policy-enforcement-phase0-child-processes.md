# エンジンを子プロセスとして起動する統合テストの準備と最大メモリ（フェーズ0）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ0の項目3として、エンジン`minase`の実行ファイルを起動する統合テストのそれぞれについて、対話のセッションかサブコマンドか、子プロセスが探索の準備をするかどうか、および子プロセスを含む最大メモリを調べる。
設計書のフェーズ3は、テストがエンジンを起動する処理を1つの補助の関数群（以下、起動の補助）にまとめ、対話のセッションを始めるときに、準備の種類（準備しない、置換表1 MiBと固定ネットで準備する、準備の失敗を期待する、の3つ）を必ず指定させる。本測定は、各テストがどの種類に当たるかを決める材料である。
置換表は探索の結果を覚えておく表であり、以下で容量に触れる「表」は置換表を指す。

## コマンドライン

測定は2026年12月9日に行った。
対象のテストバイナリだけを既定のフィーチャとCargoのtestプロファイルでビルドし、ビルドのメモリを含めないために、`--no-run`のJSON出力で得た実行ファイルを直接起動した。

```console
cd data/worktrees/test-policy-enforcement
d=/tmp/minase-plans/b0-child
export CARGO_TARGET_DIR="$d/target"
cargo test --locked -j 4 -p minase \
  --test debugging_tools --test io_log --test lishogi_import \
  --test lishogi_validation --test match_runner --test rules_cli \
  --test search_cli --test selfplay_generation --test spsa_options \
  --no-run --message-format=json > "$d/build-minase.jsonl" 2> "$d/build-minase.log"
cargo test --locked -j 4 -p minase-trainer \
  --test calibration --test diagnostics --test fm --test lambda_cli \
  --test simple --test train_cli \
  --no-run --message-format=json > "$d/build-minase-trainer.jsonl" 2> "$d/build-minase-trainer.log"
```

各実行は、`systemd-run --user --scope -p MemoryAccounting=yes`で作った新しいscopeの中で`timeout 90s <実行ファイル> --test-threads=1`として起動し、終了の直後にそのscopeのcgroup v2の`memory.peak`を読んだ。
テストを1件だけ測るときは、末尾に`--exact <テスト名>`を足し、1件だけが実行されたことをログで確かめた。
`TMPDIR`は`/tmp/minase-plans/b0-child/tmp`とした。

## エンジン

測定の対象は、ブランチ`test-policy-enforcement`のコミット`9980d295`であり、この時点のmasterと同じである。
規則セットと、評価関数のネット（ニューラルネットの重みのファイル）は、各テストが指定するものをそのまま使った。表の「固定ネット」は`crates/minase/nets/test-layer-stack.bin`を指す。

## 環境

測定に使った計算機は、作業機（Intel Core Ultra 7 265KF、20コア20スレッド、メモリ30 GB）、Linux 6.18.65-1-lts、rustc 1.100.0、Cargo 1.100.0である。
測定の前に`pgrep -af '[m]inase (match run|spsa)|[m]atch_runner|[s]psa_runner'`で進行中の棋力測定がないことを確かめた。
同じ計算機で、別の設計書のための測定のビルドと、対局サイトLishogiのBotが並行して動いていた。
`memory.peak`は、テストバイナリ、子、孫、および計測用のシェルを含むcgroup全体が同時に使っていたメモリの合計の最大値である。ページキャッシュとカーネルのメモリも含むので、各プロセスの最大常駐メモリの合計とは一致しない。ファイルのキャッシュは消していないので、実行の順序で値が変わり得る。

## 結果

`minase`の実行ファイルを参照するソースは、[点検](../../audits/test-policy-enforcement-2026-12-04.md)と同じ10ファイルであり、2026年12月4日の点検の対象のコミット`c6b1305d`から該当するテストのソースに差はなかった。
`match_runner/network.rs`は`match_runner.rs`が取り込むモジュールなので、テストバイナリは9本である。
`minase-core`と`minase-trainer`の統合テストに、`minase`の実行ファイルを起動するものはない。
プロセスの中でプロトコルを呼ぶ`network_loading.rs`は対象にしていない。

### `minase`との対話セッション

表の「準備の失敗」は`isready`または`new`への失敗応答を期待する場合を指す。
起動時の引数拒否、ログの作成失敗、診断の失敗は区別した。
「なし」はオプションを送らないことを示し、置換表を確保するかどうかとは区別する。

| ファイルと起動箇所 | テスト | 対話 | 準備 | `USI_Hash`／`memory` | `EvalFile` | 探索 | 準備の失敗 | フェーズ3の仮分類 |
|---|---|---|---|---|---|---|---|---|
| `debugging_tools.rs:9` `usi_session` | `perft_accepts_d_output_with_lion_and_deferred_promotion` | USI | なし | なし | なし | αβ探索なし。`perft 1`による合法手の列挙 | なし | 準備しない |
| 同上 | `bench_succeeds_as_a_usi_command` | USI | `isready` | なし（対局用256 MiB） | 固定ネット | `bench depth 1`。対局用とは別に256 MiBの表 | なし | 1 MiBと固定ネットで準備する。`bench`独自の表は対象外 |
| 同上 | `diagnostic_write_failure_ends_the_process` | USI | なし | なし | なし | なし。`nn-fixture out`の出力先で失敗 | なし | 準備しない |
| `io_log.rs:49,121` `command`＋`spawn` | `usi_session_records_handshake_search_and_exact_stdout` | USI | `isready` | なし（256 MiB） | 固定ネット | `go depth 1` | なし | 1 MiBと固定ネットで準備する |
| `io_log.rs:49,63` `command`＋`run` | `cecp_session_records_both_directions` | CECP | なし | なし | なし | なし。`ping 17` | なし | 準備しない |
| `io_log.rs:49,204` `command`＋`output` | `existing_log_is_preserved_and_startup_fails` | USI指定。対話開始前に終了 | なし | なし | なし | なし | なし（既存ログで起動失敗） | 準備しない |
| `io_log.rs:49,63` `command`＋`run` | `logging_preserves_stdout_byte_for_byte` | USI。ログなしとありを順に起動 | 両方に`isready` | なし（各256 MiB） | 固定ネット | なし。`position startpos`、`moves`、`state` | なし | 準備しない。両方から`isready`を除く |
| `rules_cli.rs:25` | `missing_ruleset_flushes_the_protocol_error_and_exits_one` | USI／CECP／`dev usi-random`のUSI | 順に`isready`／`new`／`isready` | すべてなし | すべてなし | なし | すべて規則未設定 | 準備の失敗を期待する（3起動とも） |
| `search_cli.rs:28` | `cecp_rejects_mcts_at_startup` | CECP指定。対話開始前に終了 | なし | なし | なし | なし | なし（CECPとMCTSの組合せで起動失敗） | 準備しない |
| `search_cli.rs:6` `session` | `cecp_alpha_beta_responds_to_protover` | CECP | なし | なし | なし | なし。`protover 2`と`ping 17` | なし | 準備しない |
| 同上 | `missing_mcts_model_ends_the_process_without_readyok` | USI（MCTS） | `isready` | なし | なし | なし | `NnModel`未指定 | 準備の失敗を期待する |

成功する準備をしているのに探索しない対話テストは、`io_log.rs`の`logging_preserves_stdout_byte_for_byte`だけである。
失敗の検証で準備を要求する`missing_ruleset_flushes_the_protocol_error_and_exits_one`と`missing_mcts_model_ends_the_process_without_readyok`は、探索しないが準備要求を残す。
設計書が求める本番の既定容量の照合先は別にあり、`crates/minase/src/protocol/usi.rs`の`isready_allocates_the_default_transposition_table_before_the_first_go`はプロセス内のテストである。
この1件は、子プロセスの固定値1 MiBへの移行対象ではない。

### `minase`のサブコマンド

次表では、どの起動にも直接の`isready`、`new`、`USI_Hash`、`memory`、`EvalFile`のプロトコル送信がない。
`--hash-mb`と`--eval-file`はプロトコルではなくCLIの引数である。
フェーズ3の3分類は対話セッション用なので、この表と次表の直接の起動はすべてサブコマンド用の補助に振り分ける。

| ファイルと起動箇所 | テスト | サブコマンド | 容量とネット | 子プロセス内の準備と探索 | 準備の失敗 |
|---|---|---|---|---|---|
| `lishogi_import.rs:44` `import` | `games_filter_in_specified_order_and_preserve_details_and_records` | `data lishogi games`（並列数1と2） | 1 MiB／固定ネット | ネットを読み、各棋譜のワーカーが表を確保して200ノード指定で教師付け | なし |
| 同上 | `openings_keep_unrated_unfinished_games_and_stop_before_illegal_moves` | `data lishogi openings`（並列数2） | 1 MiB／固定ネット | 各候補の採否を200ノード指定の探索で決定 | なし |
| 同上 | `invalid_input_reports_line_and_does_not_leave_an_output` | `data lishogi games` | 1 MiB／固定ネット | ネットを読んでから壊れたNDJSONを拒否。置換表と探索なし | なし（入力エラー） |
| 同上 | `existing_outputs_are_preserved` | `data lishogi games` | 1 MiB／固定ネット | ネットを読み、既存出力を拒否。置換表と探索なし | なし（出力の衝突） |
| `lishogi_import.rs:334` ローカルの`command` | `opening_generation_cli_requires_zero_random_moves_and_one_game_per_line` | `data selfplay generate` | 1 MiB／固定ネット | `--random-moves 1`をネット読込前に拒否。`0`では指定局面から400ノード指定で探索 | なし（不正な引数の組合せ） |
| `lishogi_import.rs:470,597` | `inspect_dump_reports_entry_fields_and_summarizes_all_games` | `data selfplay inspect`（`--dump 1`、破損ファイルの検査） | なし | なし | なし（破損ファイルの拒否を含む） |
| `lishogi_import.rs:615` | `selfplay_summary_counts_saved_entries_and_discards_capped_games` | `data selfplay generate`（最大手数61と60） | 1 MiB／固定ネット | ネットと表を使用。100ノード指定。上限60では開始局面で打ち切る | なし |
| `lishogi_import.rs:709` | `missing_eval_file_exits_with_usage_error` | `data lishogi openings` | 容量の指定なし。`--eval-file`欠落 | 引数解析で終了 | なし（必須引数なし） |
| `lishogi_validation.rs:43,55` `Directory::{command,run}` | `real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries`、`two_accepted_games_keep_order_and_have_no_gap_after_exclusion`、`actual_replay_distinguishes_illegal_moves_from_moves_after_game_end` | `data lishogi validation` | なし | 棋譜再生のみ。ヘッダは`NoSearch` | なし |
| 同上 | `invalid_input_contract_reports_line_and_removes_output`、`existing_output_or_report_is_preserved_without_creating_the_other` | `data lishogi validation` | なし | なし | なし（入力エラーまたは出力の衝突） |
| `selfplay_generation.rs:36,43` `minase`＋`generate` | `omitting_sparse_search_preserves_teacher_bytes` | `data selfplay generate`（`--random-moves 0`と`4`） | 1 MiB／固定ネット | 32ノード指定の自己対局 | なし |
| 同上 | `invalid_sparse_search_options_never_start_generation` | `data selfplay generate` | 1 MiB／固定ネット | 疎な探索のオプションをネット読込前に拒否 | なし（入力エラー） |
| 同上 | `sparse_book_has_scored_and_valueless_moves_and_inspect_agrees_with_log` | `data selfplay generate` | 1 MiB／固定ネット | 32ノードと8ノード指定の自己対局 | なし |
| `selfplay_generation.rs:36,223` `minase` | `sparse_book_has_scored_and_valueless_moves_and_inspect_agrees_with_log` | `data selfplay inspect` | なし | なし | なし |
| `spsa_options.rs:6` | `invalid_fixed_options_exit_with_code_two_before_starting_the_engine` | `spsa` | 容量の指定なし。`--option EvalFile=a`と`--option evalfile=b` | 名前重複を引数解析で拒否。孫エンジンの起動、オプション送信、探索はいずれもなし | なし（入力エラー） |

サブコマンドでネットを読んでも探索しない例は`invalid_input_reports_line_and_does_not_leave_an_output`と`existing_outputs_are_preserved`である。
これらはセッション補助から`isready`を除く変更とは別であり、サブコマンド内でネットを読む順序はフェーズ3の対象外である。

#### `match run`が起動する孫プロセス

`match run`はUSIの事前確認と各局で、`usi`への応答の後、`RuleSet`、明示された`USI_Hash`、`ResignValue`、追加オプション、`isready`の順に送る（`harness/engine/{probe,process}.rs`）。
各局ではネットの照合後に`usinewgame`も送る。
再開時の事前確認には保存された容量を渡し、報告された既定と同じなら各局への送信は省く（`bin/minase/match_runner/resume.rs`）。
CECPでは事前確認も各局も、`xboard`、`protover 2`、`option RuleSet`と追加オプション、`memory`、`new`の順に準備し、最後に`ping`で応答を確かめる。
`random`の実体は、実行中の`minase`を`dev usi-random`で起動した孫プロセスである。
事前確認はこの指定を起動せず、対局のときだけ`RuleSet`、`ResignValue`、`Seed`と`isready`を送る。
`random`は`go`に対し合法手から一様に選び、`isready`では規則設定だけを確認するので、ネットと置換表は準備しない。
以下の`sh`はテストが用意するローカルの代替エンジンであり、`go`への応答は投了の定型文なので実際の探索はない。

| ファイルと起動箇所（`match_runner.rs`からの行番号） | テスト | 子のサブコマンドと孫の準備 | 孫への容量とネットの指定 | 探索 | 準備の失敗 |
|---|---|---|---|---|---|
| 60 `run_random_match` | `random_usi_match_output_is_independent_of_concurrency` | 新規`match run elo`を並列数1と4で実行。両側`random`に各局で`isready` | なし | `go nodes 1`。ランダム着手 | なし |
| 129 `run_minase_candidate_match` | `minase_cecp_match_is_failure_free_and_matches_usi` | 新規`match run elo`を2回。候補は本物の`minase`（CECP`new`／USI`isready`）。各回の基準は`random` | 候補CECPに`option EvalFile=<固定ネット>`と`memory 256`、候補USIに固定ネットの`EvalFile`（`USI_Hash`なし、既定256 MiB）。基準は両方なし | 固定深さ1。USIは`go`、CECPは`sd 1`で深さを指定して対局 | なし |
| 236 ローカルの`run` | `resume_fills_the_lowest_gap_and_preserves_later_records` | 新規`match run gsprt`と`--resume`。両側`random`、実行局だけ`isready` | なし | `go depth 1`。ランダム着手 | なし |
| 325 | `ponder_invalid_conditions_do_not_create_run_directory` | 新規`match run`、固定深さでの`--ponder`を拒否。孫なし | なし | なし | なし（入力エラー） |
| 428 `resume_run` | `resume_reports_ponder_counts_from_both_saved_pairs` | `match run --resume`、保存済みの2ペアの集計、孫なし | なし | なし | なし |
| 515 `small_gsprt_run` | `gsprt_invalid_hypotheses_fail_before_creating_a_run` | 新規`match run gsprt`、`elo0 == elo1`を拒否。孫なし | なし | なし | なし（入力エラー） |
| 558 | `non_default_hypotheses_reach_manifest_and_statistics_output` | 新規`match run gsprt`。両側`sh`へ事前と各局で`isready` | なし | `go`に投了を返すだけ | なし |
| 428 `resume_run` | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | `match run --resume`。集計だけの呼び出しと仮説不一致の拒否では孫なし。正常に追加するペアは両側`random`に`isready` | なし | 追加ペアはランダム着手 | なし（仮説不一致を含む） |
| 同上 | `resume_records_only_invocations_that_execute_games` | `match run --resume`。追加するペアだけ両側`random`に`isready` | なし | 追加ペアはランダム着手 | なし（無効なペア数を含む） |
| 同上 | `resume_mode_arguments_fail_before_loading_a_run`、`resume_rejects_changed_engine_conditions_without_writes`、`resume_cli_rejects_invalid_manifest_without_writes` | `match run --resume`。引数、エンジン条件、またはmanifestを検査して拒否。孫の準備なし | なし | なし | なし（準備前に拒否） |
| 807 | `resume_rejects_recorded_commit_digest_mismatch_before_engine_start` | `match run --resume`。`commit:`のキャッシュと保存値を照合して起動前に拒否 | なし | なし | なし（準備前に拒否） |
| 878,932,949 | `commit_startup_arguments_are_forwarded_recorded_and_restored` | 新規`match run elo`と`--resume`。`commit:HEAD`のキャッシュに置いた`sh`へ、事前と各局で`isready`。異なる作業ディレクトリからの再開は起動前に拒否 | 新規は送らず、再開時の事前確認は256、既定と一致するため再開した各局には送らない。`EvalFile`なし | `go`に投了を返すだけ | なし |
| 428 `resume_run` | `resume_uses_recorded_hypotheses_and_restores_command_defaults` | `match run --resume`。両側`sh`へ事前と各局で`isready` | 最初の再開は事前に両側16、各局には送らない。変更後の再開は事前に32／16、各局には候補だけ32。`EvalFile`なし | `go`に投了を返すだけ | なし |
| 1102と428 `resume_run` | `usi_options_are_forwarded_recorded_and_restored_for_each_engine` | 新規`match run elo`と`--resume`。両側`sh`へ事前と各局で`isready` | 候補32／基準64。`EvalFile`なし。`NnBatchSize`等の追加オプションを準備前に送る | `go`に投了を返すだけ | なし |
| 1259 | `usi_option_probe_rejects_invalid_requests_before_initialization` | 新規`match run`。片側`sh`の`usi`宣言を読むが、未宣言または範囲外のオプションを`isready`より前に拒否 | なし | なし | なし（準備前に拒否） |
| 1295 | `additional_options_reject_random_before_engine_start` | 新規`match run`。`random`への追加オプションを起動前に拒否 | なし | なし | なし（準備前に拒否） |
| 1366 | `report_cli_rejects_invalid_manifest_without_writes` | `match report`。不正manifestを拒否。孫なし | なし | なし | なし（入力エラー） |
| `network.rs:41`の`start`と428 `resume_run` | `network::network_checksums_are_recorded_and_resume_checks_values_and_null_for_both_sides` | 新規`match run elo`と`--resume`。片側`sh`には事前と各局で`isready`、他方`random`には各局で`isready`。再開時に片側のチェックサムの欠落状態が変わる場合は事前確認で拒否 | 新規および各局で`USI_Hash`なし、再開の`sh`の事前確認だけ256。`EvalFile`なし、`NnModel=<一時ディレクトリ>/network.txt` | 成功局でランダム着手、`sh`は`go`で投了 | あり（再開のチェックサム不一致の分岐） |
| 同上 | `network::network_failure_mid_run_keeps_completed_pairs_and_resume_replays_only_missing_pairs` | 新規`match run elo`と`--resume`。候補`sh`の各局の`isready`で途中から違うチェックサムを返させる。基準は`random` | 同上 | 完了局でランダム着手、`sh`は`go`で投了 | あり（対局途中の初期化）。修復後はなし |
| `network.rs:41` `start` | `network::network_probe_format_errors_name_the_side_and_do_not_create_a_measurement` | 新規`match run elo`、片側`sh`へ事前確認の`isready`だけを送る | `USI_Hash`、`EvalFile`なし。`NnModel=<一時ディレクトリ>/network.txt` | なし | あり（不正形式または重複したチェックサム） |

孫のうち実際に置換表と固定ネットを準備して探索するのは、`minase_cecp_match_is_failure_free_and_matches_usi`の候補だけである。
孫も1 MiBに揃えるなら、対局を作るCLIで`--candidate-hash 1`を渡すのが対応する変更点である。
これは直接の対話セッション補助の引数とは別であり、`random`や`sh`へ一律に固定ネットや容量を送る理由はない。
探索せず`isready`を受ける`sh`のテストは、その通信自体や異常応答を検査しており、探索資源は確保しない。

### 別の実行ファイル

次表の起動はすべてサブコマンドであり、USI／CECPの準備、`USI_Hash`／`memory`、`EvalFile`の送信、対局用の探索、および準備の失敗の期待はいずれもない。
学習や静的評価の診断は対局用の探索に数えない。
`sh`による代替エンジンのプロトコルは前節に示した。

| ファイル（各crateの`tests/`からの相対パス）と起動箇所 | テスト | 実行ファイルとサブコマンド |
|---|---|---|
| `minase-trainer/calibration.rs:209` `calibration_cli` | `command_and_training_record_identical_scales_and_file_values_round_trip` | `minase-trainer data calibrate`、先読みなしと`gamma=0.9, plies=40` |
| `minase-trainer/calibration.rs:209,226` `calibration_cli`／`train_cli` | `zero_scores_are_undetermined_and_existing_calibration_outputs_are_untouched`、`search_bounds_warn_once_per_class_and_are_recorded_without_stopping` | `minase-trainer data calibrate`と`pst train`。前者のテストは両コマンドで尺度が未確定のため終了コード1を期待 |
| `minase-trainer/diagnostics.rs:161` `Fixture::run` | `failed_removal_is_saved_before_the_command_returns_exit_code_one` | `minase-trainer diag nnue-removal`。失敗結果を書き出して終了コード1。`Fixture::success`と`diagnose`を使う他のテストはプロセス内呼び出し |
| `minase-trainer/fm.rs:301` | `quarter_stdout_is_one_saved_report_line` | `minase-trainer fm quarter` |
| `minase-trainer/lambda_cli.rs:152,259` | `teacher_commands_require_lambda_and_cli_rejects_missing_or_invalid_values`、`pst_fm_joint_and_pst_comparison_require_an_explicit_teacher_scale_source` | `minase-trainer pst train`。`--lambda`の欠落と`NaN`、および教師尺度の指定の欠落を拒否。他のサブコマンドのパーサーはプロセス内で検査 |
| `minase-trainer/simple.rs:107` | `simple_check_and_bench_reject_invalid_scale_before_loading` | `minase-trainer nnue check-equivalence`。入力読込前に不正な尺度を拒否。benchの検査はプロセス内 |
| `minase-trainer/train_cli.rs:198` | `invalid_teacher_scale_exits_before_reading_input` | `minase-trainer nnue train layerstack`。入力読込前に不正な尺度を拒否 |
| `minase-trainer/train_cli.rs:688` | `cli_time_limit_preserves_checkpoint_and_resume_matches_continuous_training` | `minase-trainer nnue train layerstack --resume … --time-limit-hours 1`。保存上すでに2時間を費やした入力で終了を検査 |
| `minase-trainer/train_cli.rs:756` | `cpu_bench_reads_mnsd_and_reports_the_requested_profile` | `minase-trainer nnue bench-step layerstack --device cpu --threads 1 --batch 1 --steps 2 --profile`。学習1ステップの計測コマンドであり、エンジンの`bench`とは別 |
| `minase/lishogi_validation.rs:141` | `real_games_round_trip_with_lishogi_headers_moves_and_terminal_entries` | `git rev-parse HEAD`。教師データのヘッダと照合 |
| `minase/match_runner.rs:771,782,829,840` | `resume_rejects_recorded_commit_digest_mismatch_before_engine_start`、`commit_startup_arguments_are_forwarded_recorded_and_restored` | `git clone --shared --no-checkout`と`git rev-parse HEAD`。両方ともローカル。テストが作ったキャッシュを使うので孫エンジンのビルドを要求しない |

このほか、教師データを生成する`minase`のサブコマンドは、生成コミットと作業ツリーの状態を取得するために`git rev-parse HEAD`や`git status --porcelain`を起動する。
該当の時間とメモリも各テストの測定に含まれる。

### cgroupのメモリの最大

#### テストバイナリ単位

| crate | テストバイナリ | `memory.peak`（バイト） | MiB | 成功 | 無視 |
|---|---|---:|---:|---:|---:|
| `minase` | `debugging_tools` | 964296704 | 919.6 | 3 | 0 |
| `minase` | `io_log` | 494297088 | 471.4 | 4 | 0 |
| `minase` | `lishogi_import` | 463880192 | 442.4 | 8 | 0 |
| `minase` | `lishogi_validation` | 15474688 | 14.8 | 5 | 0 |
| `minase` | `match_runner`（`network`も含む） | 523124736 | 498.9 | 22 | 0 |
| `minase` | `rules_cli` | 12615680 | 12.0 | 1 | 0 |
| `minase` | `search_cli` | 11374592 | 10.8 | 3 | 0 |
| `minase` | `selfplay_generation` | 234217472 | 223.4 | 3 | 0 |
| `minase` | `spsa_options` | 9293824 | 8.9 | 1 | 0 |
| `minase-trainer` | `calibration` | 8347648 | 8.0 | 8 | 0 |
| `minase-trainer` | `diagnostics` | 107667456 | 102.7 | 16 | 0 |
| `minase-trainer` | `fm` | 34693120 | 33.1 | 11 | 0 |
| `minase-trainer` | `lambda_cli` | 4075520 | 3.9 | 2 | 0 |
| `minase-trainer` | `simple` | 25899008 | 24.7 | 3 | 0 |
| `minase-trainer` | `train_cli` | 194711552 | 185.7 | 14 | 3 |

いずれのバイナリも終了コード0で、失敗したテストはなかった。
`train_cli`で無視された3件は、ソースで`#[ignore]`を指定しているCUDAのテストであり、GPUは使わなかった。

#### 準備を行うテストの個別値

直接のプロトコル要求、孫へのプロトコル要求、およびCLI内で評価ネットを読み込む経路をテスト名で絞って測った。
点検が名指ししたのは表の先頭3件である。
25件すべてで指定したテストが1件だけ実行され、成功した。
孫を`usi`で確認するだけで`isready`を送らない`usi_option_probe_rejects_invalid_requests_before_initialization`は、バイナリ単位の測定に含まれる。

| テストバイナリ | テスト | `memory.peak`（バイト） | MiB |
|---|---|---:|---:|
| `debugging_tools` | `bench_succeeds_as_a_usi_command` | 959909888 | 915.4 |
| `io_log` | `usi_session_records_handshake_search_and_exact_stdout` | 494133248 | 471.2 |
| `io_log` | `logging_preserves_stdout_byte_for_byte` | 486424576 | 463.9 |
| `rules_cli` | `missing_ruleset_flushes_the_protocol_error_and_exits_one` | 11534336 | 11.0 |
| `search_cli` | `missing_mcts_model_ends_the_process_without_readyok` | 11890688 | 11.3 |
| `lishogi_import` | `games_filter_in_specified_order_and_preserve_details_and_records` | 464908288 | 443.4 |
| `lishogi_import` | `openings_keep_unrated_unfinished_games_and_stop_before_illegal_moves` | 226238464 | 215.8 |
| `lishogi_import` | `opening_generation_cli_requires_zero_random_moves_and_one_game_per_line` | 234336256 | 223.5 |
| `lishogi_import` | `selfplay_summary_counts_saved_entries_and_discards_capped_games` | 228564992 | 218.0 |
| `lishogi_import` | `invalid_input_reports_line_and_does_not_leave_an_output` | 15302656 | 14.6 |
| `lishogi_import` | `existing_outputs_are_preserved` | 18444288 | 17.6 |
| `selfplay_generation` | `omitting_sparse_search_preserves_teacher_bytes` | 233242624 | 222.4 |
| `selfplay_generation` | `sparse_book_has_scored_and_valueless_moves_and_inspect_agrees_with_log` | 234639360 | 223.8 |
| `match_runner` | `random_usi_match_output_is_independent_of_concurrency` | 105721856 | 100.8 |
| `match_runner` | `minase_cecp_match_is_failure_free_and_matches_usi` | 522432512 | 498.2 |
| `match_runner` | `resume_fills_the_lowest_gap_and_preserves_later_records` | 43114496 | 41.1 |
| `match_runner` | `non_default_hypotheses_reach_manifest_and_statistics_output` | 18759680 | 17.9 |
| `match_runner` | `gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions` | 38199296 | 36.4 |
| `match_runner` | `resume_records_only_invocations_that_execute_games` | 37036032 | 35.3 |
| `match_runner` | `commit_startup_arguments_are_forwarded_recorded_and_restored` | 19722240 | 18.8 |
| `match_runner` | `resume_uses_recorded_hypotheses_and_restores_command_defaults` | 20545536 | 19.6 |
| `match_runner` | `usi_options_are_forwarded_recorded_and_restored_for_each_engine` | 20983808 | 20.0 |
| `match_runner` | `network::network_checksums_are_recorded_and_resume_checks_values_and_null_for_both_sides` | 29151232 | 27.8 |
| `match_runner` | `network::network_failure_mid_run_keeps_completed_pairs_and_resume_replays_only_missing_pairs` | 29421568 | 28.1 |
| `match_runner` | `network::network_probe_format_errors_name_the_side_and_do_not_create_a_measurement` | 10534912 | 10.0 |

探索しない`logging_preserves_stdout_byte_for_byte`は、2回の実行を合算した値ではなく、テスト全体の同時ピークで463.9 MiBだった。
`bench_succeeds_as_a_usi_command`の915.4 MiBには、セッション用とbench用の表に加え、テスト全体の割り当てが含まれる。
`minase_cecp_match_is_failure_free_and_matches_usi`の498.2 MiBは、直接の子がサブコマンドでも実際に準備する孫がいるため、セッション補助の書き換えだけでは減らない。
表が1 MiBでも`lishogi_import`の`games_filter_in_specified_order_and_preserve_details_and_records`は443.4 MiBだった。
この値には並行に行う教師付けも含まれるので、セッションで使う置換表の大きさだけをcgroupの値から判定することはできない。

## 結論

成功する準備をしているのに探索しない対話のテストは`io_log.rs`の`logging_preserves_stdout_byte_for_byte`の1件であり、フェーズ3で準備しない種類へ移す。
探索の準備をする対話のテストのうち、置換表の容量を送っていないのは`io_log.rs`の`usi_session_records_handshake_search_and_exact_stdout`と`debugging_tools.rs`の`bench_succeeds_as_a_usi_command`の2件であり、フェーズ3で置換表1 MiBと固定ネットで準備する種類へ移す。`bench`が自分で確保する256 MiBの表は、設計書のとおり対象にしない。
準備の失敗を期待する種類に当たるのは、`rules_cli.rs`の1件（3回の起動）と`search_cli.rs`の`missing_mcts_model_ends_the_process_without_readyok`である。
残りの対話のテストは準備しない種類に、サブコマンドを実行するテストはサブコマンド用の関数に当たる。
`match run`が孫のエンジンに既定の256 MiBで準備させる`minase_cecp_match_is_failure_free_and_matches_usi`（498.2 MiB）は、対話のセッションの補助の対象ではない。フェーズ3で対局の起動引数に容量1 MiBを渡すかどうかを、設計書の完了の条件（探索の準備をする統合テストのセッションは置換表1 MiBで準備している）に照らして決める。
プロセスの中の既存のテスト`isready_allocates_the_default_transposition_table_before_the_first_go`（`crates/minase/src/protocol/usi.rs`）は、確保の前後で表の有無だけを確かめており、容量を1 MiBに変える変異を見分けられない。フェーズ3で、準備の直後に確保した表の容量を256 MiBと照合する検査を足す。
