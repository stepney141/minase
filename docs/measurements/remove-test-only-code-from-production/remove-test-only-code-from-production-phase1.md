# テストだけが使う項目の移動と削除の確認（フェーズ1）

## 目的

[本番のコードからテスト専用の項目を取り除き、再発を検査で防ぐ設計書](../../plans/archived/remove-test-only-code-from-production.md)のフェーズ1の完了の条件を確かめた結果を記録する。
フェーズ1では、[フェーズ0の記録](remove-test-only-code-from-production-phase0.md)が数えた35件の違反のうち、αβ探索のテスト用の停止点に関わる6件を除く29件を、テスト用の子モジュールへ移すか、削った。
違反とは、`test`を条件に含む`cfg`の属性などが、テスト用の子モジュールの宣言のほかにあることである。停止点は、テストが指定した手の数に達したところで探索を止める、本番の探索器の中の仕掛けである。
手元で確かめるのは、検査のスクリプト`scripts/ci/check_cfg_test.py`の違反が停止点の6件だけになったことと、テストの名前の一覧が変わっていないことである。本番のビルドの探索結果が変わっていないことは、プルリクエストの継続的インテグレーション（CI）で確かめる。

## コマンドライン

確認は2026年12月10日に行った。

```console
python3 scripts/ci/check_cfg_test.py
cargo fmt --all --check
python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
cargo nextest run -p minase --lib --features embedded-pst-search
cargo nextest list --workspace
cargo nextest list -p minase --features search-stats,tuning
```

`check_clock_exceptions.py`は、4つの構成のclippyを実行してから、時計を読む操作と待つ操作の例外を一覧と照合する。

## エンジン

対象は、ブランチ`remove-test-only-code-from-production`のコミット`1ffd7c6f`である。比較の基準は、フェーズ1のコードの変更を含まないコミット`9be299a8`である。
棋力や速度の測定ではないので、対局はしていない。

## 環境

確認に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、コンパイラはrustc 1.100.0（`0ef1bc386` 2026-11-09）、cargo-nextestは0.9.152である。

## 結果

検査のスクリプトが報告する違反は、`crates/minase/src/search/alphabeta/searcher.rs`の停止点の6件だけになった。
`cargo fmt`、4つの構成のclippy、および時計の例外の照合は成功した。`cargo nextest run --workspace`は2,115件、調整ビルドでだけコンパイルされるテストは59件、フィーチャ`embedded-pst-search`を有効にしたテストは1,130件が成功し、失敗はなかった。
テストの名前の一覧（`#[ignore]`で通常の実行から外したテストを含む）は、ワークスペースの2,152件と、フィーチャ`search-stats,tuning`を有効にした`minase`の1,488件のどちらも、変更の前後で一致した。

29件の扱いは次のとおりである。項目ごとの移し先は、実装を行ったエージェントの[作業報告](remove-test-only-code-from-production-phase1/working-report.txt)にある。

| 扱い | 件数 | 内容 |
|---|---:|---|
| テスト用の子モジュールへ移した関数 | 19 | `alphabeta/correction.rs`の8件、`alphabeta/history.rs`の5件、`alphabeta/mod.rs`の`history_decay_for_test`、`alphabeta/ordering.rs`の`order_captures`、`alphabeta/pruning.rs`の`futility_value`、`null_move_reduction`、および`allows_null_move`、`search/snapshot.rs`の`SearchSnapshot::from_parts` |
| テストのモジュールへ移した`use`文と再公開 | 6 | `protocol/usi.rs`の4件と、`search/mod.rs`の2件 |
| 削ったフィールド | 2 | 教師データの生成の結果を返す`RunReport`の`generated_games`と`committed_games` |
| 外した属性 | 1 | `SearchEvaluator`の、テストのときだけの`derive(Clone)` |
| 条件を改めた関数 | 1 | `minase-core`の`CaptureCache::capacity`を、フィーチャ`test-util`だけの条件にした |

`search/mod.rs`の再公開の1件（置換表の値の型`TtValue`）は、テスト用の子モジュール`search/test_support.rs`を新しく作って移した。この型のモジュールは`search`の中でしか見えず、`protocol/usi.rs`のテストが定義元を直接指せないからである。本番の可視性は変えていない。

`RunReport`の2つのフィールドを読んでいた4件のテストは、再利用した塊（教師の局面を分けて書き出す単位）の数`chunks_reused`、出力のディレクトリにあるファイルの名前の全件、教師のファイルのヘッダーの局数、および局を最後まで読めることを確かめる形にした。出力のディレクトリに一時ファイルが残らないことも確かめる。

`SearchEvaluator`の複製を使っていたテストの補助は、子の手を仮に指して局面の表のキーを求め、その手の記録から補正の表の添字を求める形にした。評価器は更新しない。

本番のコードの差分は、上の表の移動、削除、属性の削除、および条件の変更だけである。本番のビルドの探索結果の一致は、プルリクエストのCIの親比較（探索結果を変えないと申告したコミットの`bench`の出力を変更前と比べる検査）で確かめる。

## 結論

フェーズ1の完了の条件のうち、手元で確かめられるものを満たした。停止点を除く違反は0件になり、テストの名前の一覧は変わっていない。
