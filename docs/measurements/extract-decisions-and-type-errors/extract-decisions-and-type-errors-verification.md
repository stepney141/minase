# 判断の処理の切り出しの検証（変異による検出と、基点との出力の一致）

## 目的

[判断の処理を切り出し、エラーに型を付けてテストできるようにする設計書](../../plans/archived/extract-decisions-and-type-errors.md)の完了条件を判定するために、書き直したテストが設計書の挙げる誤り（変異）を検出することと、探索の結果、開始局面の出力、および自己対局の棋譜と統計が、変更を入れる前のビルド（基点）と一致することを確かめる。

## 手順とコマンドライン

検証は2026年12月3日に行った。
基点と変更後のreleaseビルドは、出力先のディレクトリを分けて作った。

```console
# 基点（masterの作業ツリー）
CARGO_TARGET_DIR=data/test-plans-base/target cargo build --release -p minase
# 変更後（作業用のworktree）
cargo build --release -p minase
```

以下で`<基点>`と`<変更後>`は、それぞれのビルドの実行ファイル`minase`、`<ネット>`はテスト用の固定ネットのファイル`crates/minase/nets/test-layer-stack.bin`を指す。

変異は、設計書の各フェーズの完了の条件に挙げたものを、実装を担当したエージェント（実装役）が1件ずつ実装へ入れてテストを実行し、戻した。
利用者と対話して検証とコミットを担うエージェント（主エージェント）は、そのうち5件を別の作業ツリーに入れ直して、同じテストが失敗することを確かめた。「結果」節の表の「再確認」の列に「確認」と書いた行がこの5件であり、空欄の行は実装役だけが確かめた。あわせて、表にない変異として、採用した読み筋を配列の先頭のワーカーから取る変異でも、`multipv::multipv_summary_keeps_every_ranked_line_from_the_adopted_worker`が失敗することを確かめた。

αβ探索の結果は、USIの独自コマンド`bench`で比べた。

```console
printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' <ネット> \
  | <基点または変更後> --protocol usi
```

Lishogiの棋譜からの開始局面の取り込みは、統合テストのfixtureを入力にして比べた。

```console
<基点または変更後> data lishogi openings --eval-file <ネット> \
  --input crates/minase/tests/fixtures/lishogi_import_cases.ndjson \
  --output <開始局面のファイル> --report <報告のJSON> --nodes 2000
```

自己対局の生成は、開始局面を指定した1局と、開始局面の候補を自動で作る1局を、それぞれのビルドで生成した。
開始局面には、上の取り込みが出力したファイルの1行目を使った。

```console
<基点または変更後> data selfplay generate --eval-file <ネット> --output-dir <出力先1> \
  --chunk-games 1 --openings <開始局面1行のファイル> --seed 20261203 --nodes 300 --random-moves 0 --allow-dirty
<基点または変更後> data selfplay generate --eval-file <ネット> --output-dir <出力先2> \
  --chunk-games 1 --games 1 --seed 20261204 --nodes 300 --random-moves 0 --allow-dirty
<基点> data selfplay inspect --dump 5 <出力先1または出力先2>/teacher.mnsd
```

棋譜は、基点と変更後のどちらが生成したファイルも基点の`inspect --dump`で復号して比べ、統計は塊（`--chunk-games`で区切る生成の単位）の集計JSON（`chunk-00000.json`）の全欄で比べた。

複数ワーカーの探索のテストのうち、スレッドの間の競合を扱う4件は、1件ずつテストの名前を指定して10回連続で実行した。

```console
cargo test -p minase --lib search::alphabeta::tests::team::<テストの名前> -- --exact
```

マージ前の検査として、[テストの手引き](../../guides/testing-minase-rules.md)の「マージ前の検査」節のコマンドをすべて実行した。

## 対象

基点はmasterのコミット`e473d335`、変更後はブランチ`extract-decisions-and-type-errors`のコミット`318453a6`である。その後のコミット`3d17559b`はコメントだけを変えるので、整形、clippy、およびrustdocだけを実行し直した。
規則セットは、`bench`が日本中将棋連盟の規則を表す`JCSA`、取り込みと自己対局の生成がそれぞれのコマンドの既定値である。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア）で実行した。
検証の間、同じ作業機で教師データの生成が18スレッドで動いていた。
この検証は出力の一致とテストの成否だけを比べ、時間は比べないので、負荷は結果に影響しない。

## 結果

### 変異

どの変異でも、表のテストが失敗した。テストの名前は、フェーズ1が`search::alphabeta::tests`、フェーズ2が`lishogi_import::label::tests`、フェーズ3が`selfplay_gen::play::tests`の下にある。

| フェーズ | 変異 | 失敗したテスト | 再確認 |
|---|---|---|---|
| 1 | 採用する読み筋を常に主ワーカーのものにする | `multipv::multipv_summary_keeps_every_ranked_line_from_the_adopted_worker` | |
| 1 | 採用する読み筋を先頭の1本にする | 同上 | |
| 1 | 位置でなく番号を添字に戻す | 同上 | |
| 1 | ノード数を採用したワーカーの値のままにする | 同上 | 確認 |
| 1 | 統計を採用したワーカーの分だけにする | 同上 | |
| 1 | 統計を二重に足す | 同上 | |
| 1 | 統計の合算を先頭の2ワーカーだけにする | 同上 | |
| 1 | 持ち越す評価値を主ワーカーから取る | 同上 | |
| 1 | 短縮率を採用したワーカーから取る | 同上 | |
| 1 | 経過時間を0にする | 同上 | 確認 |
| 1 | 停止の理由を固定する | 同上 | |
| 1 | `partial_score`を完了した深さの評価値で置き換える | `partial::partial_summary_preserves_completed_score_and_records_partial_score` | |
| 1 | 時計だけの探索でも中立値1000を持ち越す | `history::scaled_search_records_the_last_main_time_reduction` | |
| 1 | 深さ0の探索で前回の記録を消さない | `history::previous_search_is_cleared_when_every_worker_stops_at_depth_zero` | |
| 2 | `> 500`を`>= 500`にする | `keeps_balanced_openings_in_order_with_position_state` | 確認 |
| 2 | `> 500`を`> 501`にする | 同上 | |
| 2 | 符号つきの比較にする | 同上 | |
| 2 | 逆の条件にする | 同上、`returns_invalid_move_number_for_an_opening_beyond_the_sfen_limit` | |
| 2 | 除外の数の加算を消す | `keeps_balanced_openings_in_order_with_position_state` | |
| 2 | 採用の列への追加を消す | 同上 | |
| 2 | 先獅子の升を落として開始局面を作る | 同上 | |
| 2 | 開始局面の作成のエラーを捨てて続ける | `returns_invalid_move_number_for_an_opening_beyond_the_sfen_limit` | |
| 3 | 2つの呼び出し箇所の`SearchPhase`を入れ替える | `opening_and_regular_search_failures_identify_the_game_and_phase` | 確認 |
| 3 | 対局番号を固定値にする | 同上 | |
| 3 | 対局番号に1を足す | 同上 | 確認 |
| 3 | 終局済みと合法手なしを1つにまとめる | `search_input_preserves_game_finished_by_draw_agreement` | |
| 3 | 表示から対局番号を消す | `opening_and_regular_search_failures_identify_the_game_and_phase` | |
| 3 | `OutputError::Play`の原因を`None`にする | 同上 | |

設計書の完了条件の2は、本番の型`SearchOutcome`にテスト専用の欄がないことである。`SearchOutcome`に欄`worker_stats`はなく、`crates/minase/src/search/alphabeta/team.rs`に`cfg(all(test`で始まる属性もない。
あわせて、自己対局の生成のエラーを文字列で組み立てる箇所が残っていないことを確かめた。`crates/minase/src/bin/minase/selfplay_gen/play.rs`に`invalid_data(format!`の呼び出しはない。

### 基点との一致

| 比較 | 結果 |
|---|---|
| `bench depth 5`の15局面のノード数と最善手 | 時間の欄を除いて全行が一致（合計74,009ノード） |
| 開始局面のファイル | バイト単位で一致（2行） |
| 取り込みの報告の`retained_plies`、`retained`、`excluded_score`、`excluded_no_legal_moves` | 一致（`retained`は2、`excluded_score`は2、`excluded_no_legal_moves`は0）。報告の全体も一致 |
| 開始局面を指定した自己対局の1局（746手、記録707項目） | 復号した棋譜は、生成したコミットの行を除いて全行が一致。統計は32欄とも一致（`searched_nodes`は212,100） |
| 開始局面の候補を自動で作った自己対局の1局（310手、記録311項目） | 復号した棋譜は、生成したコミットの行を除いて全行が一致。統計は32欄とも一致（`searched_nodes`は89,700） |

自動で作った1局では、候補が捨てられる場面（`rejected_openings`）は0回だったので、候補を捨てた後の処理は出力の一致では確かめられていない。
そこで、候補を評価する探索の前に履歴の表を初期値へ戻す処理と、採用後に表を持ち越す処理を変えていないことを、差分のレビューで確かめた。

### 連続実行とマージ前の検査

| 検査 | 結果 |
|---|---|
| `panicking_worker_stops_and_joins_the_remaining_team_before_propagation` | 10回のうち10回成功 |
| `multi_worker_teams_finish_once_and_return_the_shared_table` | 10回のうち10回成功 |
| `four_worker_node_limit_never_exceeds_the_team_budget` | 10回のうち10回成功 |
| `four_worker_fixed_depth_finishes_at_the_limit_with_a_legal_move` | 10回のうち10回成功 |
| マージ前の検査（整形、clippy、`cargo test --workspace`、`scripts/ci/run_feature_only_tests.sh`、テストの手引きが挙げるフィーチャの構成5つでのrustdocとdoctest） | すべて成功。`cargo test --workspace`は失敗0件 |

## 結論

設計書の完了条件の1から6をすべて満たしたので、本ブランチの変更を採用する。
