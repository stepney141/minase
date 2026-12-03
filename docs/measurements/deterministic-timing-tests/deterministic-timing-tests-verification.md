# 時刻と処理の進み具合をテストから与える変更の検証（変異による検出と、基点との出力の一致）

## 目的

[時刻と処理の進み具合をテストから与える設計書](../../plans/archived/deterministic-timing-tests.md)の完了条件を判定する。
確かめるのは次の4点である。

- 設計書の各フェーズが挙げる誤り（実装へ一時的に入れて、テストが検出するかを確かめる誤り。以下、変異）を、書き直したテストが検出すること。
- 対象のテストに、固定時間の待機、実測の値の検査、および実時間の制限（1手の時間や秒読み）で探索を打ち切らせてその終了を待つ入力が残っていないこと。
- 探索の出力、対局の記録の内容、教師データ、および学習の結果が、変更を入れる前のビルド（基点）と一致すること。
- マージ前の検査がすべて通ること。

## 手順とコマンドライン

検証は2026年12月3日に行った。
基点と変更後のreleaseビルドは、出力先のディレクトリを分けて作った。

```console
# 基点（masterのworktree）
CARGO_TARGET_DIR=data/test-plans-base/target cargo build --release -p minase -p minase-trainer
# 変更後（作業用のworktree）
cargo build --release -p minase -p minase-trainer
```

以下で`<基点>`と`<変更後>`は、それぞれのビルドの実行ファイルがあるディレクトリ（`target/release`）を指す。

変異は、実装を担当したエージェント（以下、実装役）が1件ずつ実装へ入れ、担当のテストが失敗することを確かめて戻した。
検証とコミットを担うエージェント（以下、主エージェント）は、そのうち9件を別のworktreeに入れ直して、同じテストが失敗することを確かめた（「結果」節の表の「再確認」の列）。9件は、フェーズ1〜6のそれぞれから1件以上を選んだ。

実時間に頼る検査が残っていないことは、型の名前と待機のコードを`grep`で探し、フェーズ6で変えたテストの差分を読んで確かめた。

```console
grep -rn 'SampledClock\|TickingClock\|from_millis(30)' crates/minase/src/search/mcts/
grep -rn 'thread::sleep' crates/minase/src/harness
grep -n 'from_millis(10)' crates/minase-trainer/src/nnue/train/supply.rs
git grep -nE '\b(Link|ProcessLink|ScriptedLink)\b' -- crates ':!crates/minase/src/harness'
```

モンテカルロ木探索（MCTS）の出力は、USI（エンジンとGUIの通信規約）の独自コマンド`bench`で比べた。
1回の推論に送る局面の数の上限`batch`は、1、16、および256の3通りである。

```console
printf 'bench nodes 800 batch <batchの値>\nquit\n' | <基点または変更後>/minase --protocol usi --search mcts
```

出力は、経過時間`elapsed-ms`と速度`sps`の値を除いて、全行を`diff`で比べた。

プロトコルの応答、対局の記録、αβ探索の出力、教師データ、および学習の結果は、[テストを判断のある段で検査する設計書のフェーズ0の記録](../test-granularity-fixes/test-granularity-fixes-phase0.md)が固定した採取と比較のスクリプトで比べた。
このスクリプトと基点の出力は、その設計書のブランチ`test-granularity-fixes`の`docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/behavior/`にあり、そのブランチのworktreeから参照した。以下で`<behavior>`はこのディレクトリを指す。
`<behavior>/base`は、本検証の基点と同じコミット`e473d335`のビルドから採取した出力である。
採取は作業用のworktreeの最上位のディレクトリで実行した。教師データの生成が、実行したディレクトリのリポジトリのコミットをヘッダに書くからである。`--commit`には、変更後のコミットの完全なハッシュを渡す。

```console
PYTHONPATH=<behavior>/../timing python3 -B <behavior>/capture.py <変更後>/minase <変更後>/minase-trainer <出力先> \
  --net crates/minase/nets/test-layer-stack.bin --pst-init <behavior>/pst-init-lishogi.bin \
  --commit e9de97abf3af7b32ed749737d8da495d2623f8b9
python3 -B <behavior>/compare.py <behavior>/base <出力先>
```

`capture.py`が比べる内容は次のとおりである。

| 範囲 | 比べる内容 |
|---|---|
| プロトコルと対局 | `usi`への応答と、CECP（XBoardの通信規約）の`xboard`の後の`protover 2`への応答。合法手から無作為に選んで指す校正用のエンジン`random`同士を固定のシードで指させた2局の、着手の列、終局の理由、および勝敗 |
| 探索 | αβ探索の`bench`の15局面の、ノード数と最善手 |
| 教師データ | 固定のシードで生成した8局の、規則、局面、着手、および教師の値 |
| 学習器 | 固定のシードのCPUでの4種類の学習が書き出すネットのファイルのSHA-256。4種類は、評価関数NNUE、駒と升の表PST、PSTに駒の組の項を足すFM、およびPSTとFMの同時学習である |

実行の時刻、所要時間、最大常駐メモリ、およびチェックポイント全体のハッシュは比べない。

学習器のbench（1回の更新にかかる時間を区間ごとに測るサブコマンド）は、出力のJSONのキーの集合を比べた。値は実測なので比べない。`<教師データ>`には、上の採取で生成した8局の教師データのファイルを使った。

```console
<基点または変更後>/minase-trainer nnue bench-step <layerstackまたはsimple> --device cpu --threads 1 \
  --batch 1 --steps 2 --seed 1 --lambda 0.75 --teacher-cp-per-logit 1072.65 --profile --data <教師データ>
```

時間制御つきの対局のスモークテストは、変更後のビルドで`random`同士を2ペア（4局）指させ、標準出力に出る異常の集計の行を読んだ。基点との比較ではなく、異常が出ないことだけを確かめるので、変更後だけを実行した。持ち時間は2,000ミリ秒、1手ごとの加算は50ミリ秒である。

```console
<変更後>/minase match run --run-dir <実行ディレクトリ> --seed 7 --rules JCSA \
  --candidate random --baseline random --each "time=2000+50" --concurrency 2 elo --pairs 2
```

実際のスレッドまたは子プロセスを起動し、その間の受け渡しの順序を確かめるテスト7件は、1件ずつ名前を指定して10回連続で実行した。

```console
cargo test -p minase --lib -- <テストの名前> --exact --test-threads=3
```

マージ前の検査として、[テストの手引き](../../guides/testing-minase-rules.md)の「マージ前の検査」節のコマンドをすべて実行した。

## 対象

基点はmasterのコミット`e473d335`、変更後はブランチ`deterministic-timing-tests`のコミット`e9de97ab`である。
規則セットは、`bench`と`match run`がJCSA（日本中将棋連盟の規則にもとづく規則の組）、教師データの生成がコマンドの既定である。
ネットは、テスト用の固定ネット`crates/minase/nets/test-layer-stack.bin`（SHA-256は`1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3`）である。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア）で実行した。
ビルドは`CARGO_BUILD_JOBS`を3または4、テストは`--test-threads`を3または4とし、`nice -n 10`を付けた。
検証の間、作業機で別の作業のテストとビルドが動いており、1分の負荷平均は7〜33だった。
負荷で実行時間は変わるが、この検証は出力の一致とテストの成否だけを読み、時間の値を合否に使わない。

## 結果

### 変異

「再確認」の列に「確認」とある行は、主エージェントも確かめた変異である。空欄は実装役だけが確かめた。

| フェーズ | 変異 | 失敗したテスト | 再確認 |
|---|---|---|---|
| 0 | 送信の経路の`record_collection`の呼び出しを消す | `sent_collection_counts_only_time_caps_beyond_the_node_limit` | |
| 0 | `collect_size`の側の`time_capped`の加算を消す | `empty_collection_counts_a_time_cap_on_collection_width` | |
| 0 | `send_size`の側の`time_capped`の加算を消す | `sent_collection_counts_only_time_caps_beyond_the_node_limit` | |
| 0 | 推論の要らないバッチで見積もりを0にする | `batches_without_evaluation_preserve_the_last_time_per_leaf` | |
| 0 | 予算がなくても時間で幅を絞る | `time_does_not_reduce_batches_without_a_budget_or_before_ponderhit` | |
| 0 | 先読みの的中の前に時間で幅を絞る | 同上 | |
| 0 | CECPの`ping`を`go`より先に送る | `cecp_turn_sends_go_before_ping_and_reads_through_the_matching_pong` | |
| 1 | softの検査を収集の冒頭だけにする | `pipeline_regression_soft_limit_interrupts_collection_during_inference` | |
| 1 | 停止のときに送信済みの葉の結果を捨てる | `pipeline_regression_external_stop_applies_in_flight_and_cancels_collected_leaves` | |
| 1 | 収集済みの葉の経路を取り消さない | 上の2件と`pipeline_regression_capacity_applies_in_flight_and_cancels_before_stopping`など | |
| 1 | 待ち時間を送信の時刻から数える | `pipeline_wait_time_starts_when_receive_is_chosen_not_when_sent`（期待7ミリ秒、変異10ミリ秒） | |
| 1 | 無期限の容量待ちを飛ばす | `pipeline_regression_capacity_applies_in_flight_and_cancels_before_stopping`（待機0回） | |
| 1 | 1度起きただけで容量待ちを終える | 同上（待機1回） | 確認 |
| 2 | 先読みの外れの2回目の受信に期限を配り直す | `ponder_miss_uses_one_response_deadline` | |
| 2 | 先読みの停止の時間を次の`go`から引かない | `ponder_miss_uses_one_response_deadline`、`ponder_miss_debits_stop_and_position_time_and_counts_thinking_from_stop` | |
| 2 | 残り時間を`position`の送信の前に計算する | `ponder_miss_debits_stop_and_position_time_and_counts_thinking_from_stop` | |
| 2 | 外れの思考時間を次の`go`から数える | 上の2件 | |
| 2 | 的中のときに相手の手番の時間を足す | `ponder_hit_excludes_opponent_time_and_uses_updated_clock` | |
| 2 | 経過をミリ秒に切り捨てる | `movetime_forfeit_takes_precedence_over_resignation` | |
| 2 | 時間切れより投了を先に扱う | 同上 | |
| 2 | CECPの1回目の期限を`go`の直前から数える | `cecp_turn_uses_separate_thinking_and_receive_origins`、`cecp_turn_times_out_if_move_is_late_after_ping_send`、`cecp_turn_times_out_if_matching_pong_is_late_after_move` | |
| 2 | CECPの2回目の期限を`go`の直前から数える | `cecp_turn_uses_separate_thinking_and_receive_origins`、`cecp_turn_times_out_if_matching_pong_is_late_after_move` | |
| 2 | CECPの着手を`pong`を待たずに受理する | 同上 | 確認 |
| 3 | 停止の応答の受理の前に資源を読む | `record_reads_resources_only_after_both_ponder_responses` | |
| 3 | 一方を止めて資源を読んでから、もう一方を止める | 同上 | 確認 |
| 3 | 打ち切り、不正手、応答なし、時間切れのそれぞれで、一方のプロセスを資源の読み取りへ渡さない | `cutoff_records_both_engine_resources`、`illegal_move_records_both_engine_resources`、`missing_response_records_both_engine_resources`、`time_forfeit_records_both_engine_resources` | |
| 3 | CECPの初期化で`pong`を待たない | `cecp_initialization_consumes_only_through_matching_pong`、`cecp_initialization_times_out_without_matching_pong` | |
| 3 | 接続が切れた場合と応答がない場合の分類を入れ替える | `response_channel_classifies_disconnect_and_timeout` | |
| 3 | 設定の問い合わせで初期化のエラーの原因を文字列に変える | `cecp_preflight_preserves_initialization_error_source` | |
| 4 | 同時に処理する仕事の枠を1つ広げる | `bounds_work_started_before_the_consumer_returns_a_slot` | 確認 |
| 4 | 仕事を消費する前に枠を返す | 同上 | |
| 5 | 供給の時間に更新を含める | `bench_supply_time_excludes_measured_updates` | |
| 5 | 速度の分母に全体の秒数を使う | `bench_report_uses_supply_seconds_and_averages_update_milliseconds`、`simple_checkpoint_bench_report_excludes_diagnostic_seconds` | 確認 |
| 5 | 最後の更新だけを採る | 上の2件など | |
| 5 | 供給の秒とミリ秒を取り違える | 上の2件 | |
| 5 | 診断の時間を引かない | `simple_checkpoint_bench_report_excludes_diagnostic_seconds` | |
| 5 | LayerStackとSimpleのそれぞれで、CPUの更新の経路が計測せずに0を返す | `layerstack_cpu_bench_reports_backward_and_optimizer_intervals`、`simple_cpu_bench_reports_backward_and_optimizer_intervals` | |
| 6 | USIの要求で秒読みを落とす | `byoyomi_go_requests_keep_the_session_margin_and_workers` | |
| 6 | USIの要求で設定した余裕を落とす | 同上 | 確認 |
| 6 | 先読みを通常の探索として渡す | 同上 | |
| 6 | 時間で止まったときだけ完了を2度送る | `four_worker_byoyomi_search_and_ponderhit_return_legal_pv_at_deadline` | |
| 6 | 時間で止まったときだけ、返す置換表を捨てる | 同上 | |
| 6 | 探索用の制限は正しいまま、表示用の予算だけを消す | `completed_ponder_reports_its_clock_budget_once` | |
| 6 | 探索中の`ponderhit`を探索のスレッドへ伝えない | `running_mcts_ponderhit_notifies_the_search_handle` | 確認 |
| 6 | 進捗の通知が1つ前の通知の経過時間を持つ | `progress_and_completion_sample_the_clock_at_each_boundary` | |
| 6 | 完了の通知が経過時間0を持つ | `progress_depths_start_at_one_and_increase_by_one`、`four_worker_fixed_depth_finishes_at_the_limit_with_a_legal_move`など | 確認 |
| 6 | 学習の記録の速度の分母を計算の秒数にする | `superbatch_record_reports_positions_per_training_second` | |
| 6 | 累計の経過秒から今回の分を落とす | `cumulative_elapsed_includes_previous_and_current_training`、`expired_session_saves_cumulative_time_without_changing_committed_weights` | |
| 6 | 累計の経過秒から前回までの分を落とす | 同上 | |
| 6 | 正しく加算した経過秒を保存に使わない | `expired_session_saves_cumulative_time_without_changing_committed_weights` | 確認 |
| 6 | 予算が尽きたときの保存し直しを飛ばす | 同上 | |
| 6 | benchが速度の欄を出力しない | `cpu_bench_reads_mnsd_and_reports_the_requested_profile` | |

フェーズ6では、実際の時計の秒読みや1手の時間で探索を止めて結果を待つテスト3件を削除し、同じ判断を時刻を与える形で確かめるテストへ検査を移した。
削除した3件については、消す前のテストが検出した変異と、検出しなかった変異を分けて確かめた。

| 削除したテスト | 消す前のテストが検出した変異 | 消す前のテストも通った変異 |
|---|---|---|
| `four_thread_byoyomi_usi_returns_legal_bestmove_and_ponder_before_deadline` | 秒読みを落とす。予想手として読み筋の先頭を出す | 先読みの的中の後の期限を探索の開始から数える。先読みを通常の探索として渡す |
| `multi_worker_teams_finish_once_and_return_the_shared_table` | 時間で止まったときだけ完了を2度送る。返す置換表を捨てる。時間による停止の要求を共有しない | なし |
| `verbose_movestats_running_ponderhit_and_clock_budget` | 表示用の予算だけを消す | 先読みの的中の後の期限を探索の開始から数える。探索中の`ponderhit`を探索のスレッドへ伝えない |

消す前のテストが検出した変異は、上の表のとおり、残したテストと追加したテストがすべて検出した。
期限を探索の開始から数える変異は、αβ探索では`deadline_searches_start_iterations_before_the_deadline`が、MCTSでは`ponder_ignores_time_until_hit_then_finishes_once_at_the_budget`が検出した。どちらも時刻を手動で進めるテストである。
消す前のテストも通った残りの2つの変異は、追加したテストが検出した。

### 実時間に頼る検査が残っていないこと

| 確かめたこと | 結果 |
|---|---|
| 読み出し回数で同期する時計の型（`SampledClock`、`TickingClock`）と、30ミリ秒の無通知を待つコードが`crates/minase/src/search/mcts/`にない | 0件 |
| `crates/minase/src/harness/`に`thread::sleep`がない | 0件 |
| 学習器が同時に処理する仕事の数を抑える枠のテスト（`crates/minase-trainer/src/nnue/train/supply.rs`）に10ミリ秒の無通知を待つコードがない | 0件 |
| 削除した3件のテストの名前が`crates/`にない | 0件 |
| フェーズ6で書き直した5件と、検査を移した先のテストが確かめる時刻と秒数が、テストの与えた値である（差分を読んで確認） | 進捗と完了の時刻は手動の時計の23、41、89ミリ秒。学習の秒数は与えた3秒、2秒、0.5秒と、保存済みの7,200秒 |
| テストで差し替えるための接続の型`Link`が、`harness`モジュールの外へ公開されていない | `harness`の外に`Link`、`ProcessLink`、`ScriptedLink`の参照は0件 |

### 基点との一致

| 比較 | 結果 |
|---|---|
| MCTSの`bench nodes 800`、`batch` 1、16、256 | 3通りとも、`elapsed-ms`と`sps`を除いて全行が一致。出力は3通りとも1,490行、15局面で、エラーの行は0件 |
| プロトコルの応答と`random`同士の2局 | 一致 |
| αβ探索の`bench`の15局面のノード数と最善手 | 一致 |
| 教師データの8局 | 一致 |
| 4種類の学習が書き出すネットのファイルのSHA-256 | 一致 |
| 学習器のbenchの出力のJSONのキーの集合 | LayerStackは19個、Simpleは37個で、どちらも一致 |

### 時間制御つきの対局のスモークテスト

時間制御つきの`random`同士の2ペアでは、不正手、エンジンの異常終了、応答の期限切れ、時間切れ、および拒否された着手がすべて0件だった。

### 連続実行とマージ前の検査

| 検査 | 結果 |
|---|---|
| `drop_waits_for_stop_response_and_reaps_engine` | 10回のうち10回成功 |
| `pipeline_regression_capacity_applies_in_flight_and_cancels_before_stopping` | 10回のうち10回成功 |
| `progress_depths_start_at_one_and_increase_by_one` | 10回のうち10回成功 |
| `four_worker_fixed_depth_finishes_at_the_limit_with_a_legal_move` | 10回のうち10回成功 |
| `four_worker_byoyomi_search_and_ponderhit_return_legal_pv_at_deadline` | 10回のうち10回成功 |
| `running_mcts_ponderhit_notifies_the_search_handle` | 10回のうち10回成功 |
| `completed_ponder_reports_its_clock_budget_once` | 10回のうち10回成功 |
| マージ前の検査（整形、clippy、`cargo test --workspace`、`scripts/ci/run_feature_only_tests.sh`、テストの手引きが挙げるフィーチャの構成5つでのrustdocとdoctest） | すべて成功。`cargo test --workspace`は2,016件成功、失敗0件、無視35件 |

### 行わなかった検証

設計書は起案の時点で、MCTSの`bench`の速度を基点と比べる条件と、MCTSの秒読みの対局で時間切れが0件であることを確かめる検証を定めていた。
利用者（AIエージェントに作業を指示し、着手とマージを許可する開発者）は2026年12月3日に、この2つを行わないと決めた。設計書はこの決定に合わせて改訂してあり、完了条件にこの2つは含まれない。
判断の材料になった測定は次のとおりである。

速度については、同じ日に、教師データの生成が約18スレッドで動いている作業機で、αβ探索の`bench`を同じ実行ファイル同士で交互に測った。毎秒のノード数の中央値の比は0.45〜0.84にばらつき、条件にしていた1%の差は判定できなかった（[測定の記録](../test-granularity-fixes/test-granularity-fixes-phase0/timing/nps-baseline.md)。ブランチ`test-granularity-fixes`にある）。

秒読みの対局については、同じ作業機で、フェーズ5までを終えた時点のビルドと基点のMCTSを、秒読み300ミリ秒、同時対局数2で指させた。10ペアの予定のうち9ペア（18局）を終えた時点で、変更後の側の時間切れで終わった対局が3局、基点の側の時間切れで終わった対局が2局あった。1手の思考時間は、変更後が中央値277.2ミリ秒、99%点286.5ミリ秒（7,752手）、基点が中央値277.3ミリ秒、99%点286.4ミリ秒（7,751手）で、290ミリ秒を超えた着手はどちらも17手だった。基点も時間切れを出したので、この条件では変更の影響を判定できない。

## 結論

改訂後の設計書の完了条件をすべて満たしたので、本ブランチの変更を採用する。
設計書が挙げた変異は、書き直したテストがすべて検出した。
対象のテストに、固定時間の待機、実測の値の検査、および実時間の制限で処理を止めて結果を待つ入力は残っていない。
MCTSとαβ探索の出力、プロトコルの応答、対局の記録の内容、教師データ、および学習の結果は基点と一致し、マージ前の検査はすべて通った。
