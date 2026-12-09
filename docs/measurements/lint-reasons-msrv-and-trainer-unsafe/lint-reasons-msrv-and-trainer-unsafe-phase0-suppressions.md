# 既存のlintの抑制を`#[expect]`へ置き換えたときの構成ごとの状態（フェーズ0）

## 目的

[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)のフェーズ0の(1)と(2)として、既存の`#[allow]`を理由つきの`#[expect]`へ置き換えたときに、恒久的な検査の4つの構成のそれぞれで抑制が充足されるかを調べ、`allow_attributes`を採るかどうかを設計書の基準（`#[expect]`にできない外側の抑制が5か所以下）で判定する。
あわせて、設計書の項目1（抑制に理由を必須にするlint）と項目3（学習器`minase-trainer`の`unsafe`の範囲を限るlint）で足すlintが、現在のコードのどこで発火するかを数える。
本書では、項目の前に置く属性`#[…]`を外側の属性、ファイルやモジュールの先頭に置いて全体に掛ける属性`#![…]`を内側の属性と呼ぶ。ルートは、ワークスペースの直下の`Cargo.toml`を指す。

## コマンドライン

測定は2026年12月9日に行った。
作業ブランチから`git worktree add --detach /tmp/minase-plans/f0/tree lint-reasons-msrv-and-trainer-unsafe`で作った一時の作業ツリーに使い捨ての差分を当て、[clippy-matrix.sh](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/clippy-matrix.sh)で、次の4つの構成のそれぞれについて`cargo clippy -j 3 --message-format=json -vv <構成の引数>`を実行した。

| 構成 | 引数 |
|---|---|
| (a) | `--workspace --all-targets` |
| (b) | `--workspace --lib --bins` |
| (c) | `-p minase --all-targets --features search-stats,tuning` |
| (d) | `-p minase --all-targets --features embedded-pst-search` |

当てた差分は3つである。
[expect.patch](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/expect.patch)は、すべての`#[allow]`を仮の理由を付けた`#[expect]`へ置き換える。
[allow-lints.patch](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/allow-lints.patch)は、元の属性のまま、ルートと学習器のlintの表に`allow_attributes_without_reason`と`allow_attributes`を足す。
[unsafe-lints.patch](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/unsafe-lints.patch)は、学習器のlintの表に`unsafe_code = "deny"`と`undocumented_unsafe_blocks = "warn"`を足す。
診断とソースの行の対応は[tabulate.py](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/tabulate.py)で求めた。

## エンジン

検査の対象は、ブランチ`lint-reasons-msrv-and-trainer-unsafe`のコミット`9980d295`であり、この時点のmasterと同じである。
ビルドの検査だけで対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

測定に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、ツールチェーンはrustc 1.100.0（`0ef1bc386` 2026-11-09）とclippy 0.1.100である。
ビルドは`CARGO_TARGET_DIR=/tmp/minase-plans/f0/target`で行った。
同じ計算機で自己対局による棋力測定が走っていると、ビルドの負荷がその結果を歪めるので、測定の前に、進行中の棋力測定がないことを確かめた。

## 結果

`crates/` のRustソースに `allow` が54件、既存の `expect` が1件あった。
設計書の54件と差はない。
内訳は `too_many_arguments` 32件、`dead_code` 12件、`result_large_err` 4件、`large_enum_variant`、`type_complexity`、`should_implement_trait` 各2件だった。
`allow` のうち内側は2件、条件つきは3件、属性内に理由があるものは1件だった。
[全55件の一覧と判定表](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/suppressions.tsv)には、属性の位置、対象項目、lint、外側か内側か、属性の条件、属性内の理由、行末および直前のコメント、各構成の結果がある。
直前のコメント列には、抑制の理由とは限らないAPI説明も転記した。

元から理由がある1件はその理由を残し、ほかの53件には仮の理由を付け、すべての `allow` を `expect` に置き換えた。
属性が有効なターゲットを `cfg` とターゲットの選択から特定し、`unfulfilled_lint_expectations` が1回でも出た構成を未充足とした。
対象ターゲットでその診断がなければ充足とした。
(b)では統合テストと `#[cfg(test)]` 下の探索テストを除外した。
`RunReport` のテスト時だけ読み出す2フィールドの属性は、(a)(c)(d)でも通常のバイナリ側で有効だった。
`FmScale` の属性は `tuning` を指定する(c)で対象外だった。
学習器は(c)(d)で対象外だが、`minase-core` の通常ライブラリは `minase` の依存であり、(c)(d)とも両方の抑制に対するClippyの診断が置き換え前の測定で出た。

| 構成 | `cargo clippy` の構成引数 | 終了コード | 未充足の診断数（ターゲット別） |
|---|---|---:|---:|
| (a) | `--workspace --all-targets` | 0 | 27 |
| (b) | `--workspace --lib --bins` | 0 | 6 |
| (c) | `-p minase --all-targets --features search-stats,tuning` | 0 | 13 |
| (d) | `-p minase --all-targets --features embedded-pst-search` | 0 | 13 |

元の `allow` 54件のうち、対象外を除いた全構成で未充足だったのは8件、全構成で充足したのは46件、充足と未充足が混ざった外側の属性は0件だった。
内側で混ざったものも0件で、`tests/common/mod.rs` は充足、`tests/common/mnsd.rs` はコンパイルされた14の統合テストすべてで未充足だった。
[分類別に抑制を名指しした一覧](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions/classification.md)に、各分類の全件と既存の `expect` の結果を記載した。
既存の `expect` は4つの構成で充足した。
設計書で発火しないと見込んだ3件に加え、`write_final_info_if_deeper`、`correction_update_bonus`、`quiet_move_ordering_value`、テストの `run_search`、および `tests/common/mnsd.rs` の抑制が未充足だった。
構成差があると見込んだ `eval/mod.rs` の `pst` モジュールの抑制は4つの構成で充足した。
混在する外側の属性は、`allow_attributes` を見送る基準である5か所を超えなかった。

### 置き換え前の属性に対する診断

元の属性を戻し、ルートと学習器のClippyのlint表に `allow_attributes_without_reason = "warn"` と `allow_attributes = "warn"` を追加した。
各構成は終了コード0だった。
件数はファイル、行、列で重複を除き、括弧内にターゲット間の重複を含む診断数を示す。

| 構成 | `allow_attributes_without_reason` | `allow_attributes` |
|---|---:|---:|
| (a) | 53 (114) | 52 (93) |
| (b) | 42 (42) | 43 (43) |
| (c) | 45 (82) | 46 (83) |
| (d) | 46 (84) | 47 (85) |

(a)では両方のlintが、`rust-version = "1.88"` の `minase-core`、`rust-version = "1.92"` の `minase`、宣言がない `minase-trainer` のすべてで発火した。
`allow_attributes_without_reason`（理由のない属性）と`allow_attributes`（外側の`allow`）の件数は、`minase-core`が1件と2件、`minase`が45件と45件、学習器が7件と5件だった。
これは、Clippy 0.1.100が各crateの宣言を使って検査した結果であり、Clippy自体を各最小版で実行した結果ではない。

### 学習器のunsafe

学習器のlint表で `unsafe_code = "deny"` と `undocumented_unsafe_blocks = "warn"` を指定すると、(a)は `unsafe_code` で終了コード101となった。
このとき出た`unsafe_code`の診断は54件であり、ターゲット（ライブラリ、実行ファイル、テストなどのビルドの単位）の間の重複を除くと、以下の30ブロックを指していた。
`unsafe_code` の `deny` だけを外して(a)を再実行すると、終了コード0で、`clippy::undocumented_unsafe_blocks` は0件だった。
ソースの `SAFETY:` コメントも確認し、コメントのないブロックはなかった。
設計書の7ファイル、30ブロックと一致した。

| ファイル（`crates/minase-trainer/src/nnue/` からの相対パス） | ブロック数 |
|---|---:|
| `gpu/device.rs` | 4 |
| `layerstack/gpu/engine.rs` | 8 |
| `layerstack/gpu/step.rs` | 1 |
| `layerstack/gpu/tests.rs` | 1 |
| `simple/gpu/engine.rs` | 10 |
| `simple/gpu/step.rs` | 1 |
| `simple/gpu/tests.rs` | 5 |

## 結論

構成によって発火が変わり`#[expect]`にできない外側の抑制は0件で、設計書の基準の5か所以下なので、`allow_attributes`を採る。
発火しない抑制は8件あり、フェーズ1で属性を削る。設計書が見込んだ3件のほかに、`too_many_arguments`の4件（`write_final_info_if_deeper`、`correction_update_bonus`、`quiet_move_ordering_value`、およびテストの`run_search`）と、学習器の統合テストの共有の補助`tests/common/mnsd.rs`の内側の`dead_code`の1件が該当した。
残る46件は、フェーズ1で理由つきの`#[expect]`（条件つきの3件は条件つきの`#[expect]`）にする。
学習器の`unsafe`は設計書と同じ7ファイルの30ブロックにあり、`SAFETY:`のコメントのないブロックはなかった。
