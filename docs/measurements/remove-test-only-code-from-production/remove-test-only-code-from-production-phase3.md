# 検査のCIへの組み込みと、完了の前の検証(フェーズ3)

## 目的

[本番のコードからテスト専用の項目を取り除く設計書](../../plans/archived/remove-test-only-code-from-production.md)のフェーズ3の完了の条件と、「検証」節の4項目の結果を記録する。
フェーズ3では、`test`を条件に含む`cfg`をテスト用の子モジュールの宣言だけに限る検査のスクリプト`scripts/ci/check_cfg_test.py`とそのテストを、継続的インテグレーション(CI)の`python`ジョブへ組み込んだ。

## コマンドライン

確認は2026年12月10日に行った。
親比較(探索結果を変えないと申告したコミットの`bench`の出力を変更前と比べる検査)は、手元で次のコマンドで実行した。

```console
python3 scripts/bench/check_bench_unchanged.py master remove-test-only-code-from-production
```

本番のコードの差分は、次のコマンドの出力から、テスト用の子モジュール(`tests/`、`tests.rs`、`test_support`)と`test_util`のファイルを除いて読んだ。

```console
git diff master...remove-test-only-code-from-production -- crates
```

## 測定対象

対象は、ブランチ`remove-test-only-code-from-production`のコミット`f9f58d41`である。
検査とビルドの確認だけを行い、対局による測定はしていない。

## 環境

手元の確認は作業機(Intel Core Ultra 7 265KF、20コア20スレッド、Rust 1.100.0)で行った。
CIはGitHubが提供する`ubuntu-latest`のランナーで実行した。

## 結果

### 検査が違反で失敗すること

使い捨てのブランチで、本番のモジュール`crates/minase/src/search/clock.rs`に`#[cfg(test)]`を付けた関数を1つ足し、masterへのプルリクエストを開いた。
CIの`python`ジョブと`rust`ジョブは29秒で失敗し、`python`ジョブのログには次の行が出た。

```text
crates/minase/src/search/clock.rs:64: the test cfg is allowed only on a child module declaration
```

`rust`ジョブの失敗は、足した関数が使われていないことを、Rustの静的検査の道具clippyが報告したものであり、検査のスクリプトによるものではない。
使い捨てのブランチとプルリクエストは、確認の後に閉じて削除した。
スクリプトのテスト(`scripts/ci/test_check_cfg_test.py`の10件)は、設計書の「検査のスクリプトのテスト」節の入力のすべてで成功した。

### 「検証」節の4項目

| 項目 | 結果 |
|---|---|
| 1. マージ前の検査 | 作業ブランチのプルリクエストのCIで、8つのジョブがすべて成功した。手元の実行の結果は[フェーズ2の記録](remove-test-only-code-from-production-phase2.md)にある |
| 2. 検査のスクリプトの違反 | 0件 |
| 3. 親比較 | 手元では、masterの先端`93170a91`と作業ブランチの先端`f9f58d41`の1組で、`bench`の出力が一致した。プルリクエストのCIでも一致した |
| 4. 本番のコードの差分 | 15ファイルの差分を主エージェント(開発者と対話して作業を進めるAIエージェント)が読み、設計書が挙げた6種類だけであることを確かめた |

項目4で読んだ差分の内訳は次のとおりである。

| 種類 | ファイル |
|---|---|
| テストだけが使う関数と`use`文の移動 | `protocol/usi.rs`、`protocol/usi/diagnostics.rs`、`search/alphabeta/correction.rs`、`history.rs`、`mod.rs`、`ordering.rs`、`pruning.rs`、`search/mod.rs`、`search/snapshot.rs` |
| `RunReport`の2つのフィールドの削除 | `bin/minase/selfplay_gen/output.rs` |
| `CaptureCache::capacity`の条件の変更 | `crates/minase-core/src/movegen/search_captures.rs` |
| 停止点の型、フィールド、初期化、および分岐の削除 | `search/alphabeta/searcher.rs` |
| `SearchEvaluator`の属性の削除 | `eval/search.rs` |
| フィーチャ`invariants`で囲んだ整合検査の追加 | `search/alphabeta/searcher.rs`、`negamax.rs`、`quiesce.rs` |

パスは、`crates/minase-core/`で始まるものを除いて`crates/minase/src/`からの相対パスであり、ディレクトリを省いたファイル名は`search/alphabeta/`の下のファイルを指す。
関数の移動に伴い、移動先のテスト用の子モジュールの宣言の公開範囲を、`mod tests`から`pub(super) mod tests`または`pub(crate) mod tests`へ広げた箇所がある。これらの宣言は`#[cfg(test)]`付きであり、本番のビルドには入らない。

## 結論

フェーズ3の完了の条件と、「検証」節の4項目をすべて満たした。
