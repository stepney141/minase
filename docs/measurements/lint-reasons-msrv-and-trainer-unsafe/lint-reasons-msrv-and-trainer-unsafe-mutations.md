# 検査が規則の違反で失敗することの確認（フェーズ1から3）

## 目的

[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)のフェーズ1から3の完了の条件として、規則に反する変更（以下、変異）を一時的に入れ、足した検査が、設計書が名前を挙げたlint、構成、または理由で失敗することを確かめる。
あわせて、フェーズ2でテストのコードの9つの表を`const`から`static`に直した前後で（Rust 1.88では、この表を`const`のまま評価できずにビルドが失敗したため）、`minase-core`のテストの名前と件数が変わらないことを確かめる。

## コマンドライン

確認は2026年12月9日に行った。
変異は、作業ブランチの変更を写した一時的な作業ツリーにだけ入れ、確認の後に取り除いた。作業ブランチには残していない。

フェーズ1と3の変異は、次の形の`cargo clippy`のコマンドで確かめた。`<対象>`は「結果」節の表に示す。

```console
cargo clippy -j 4 <対象> -- -D warnings
```

フェーズ2の変異は、手元では次のコマンドで確かめた。

```console
scripts/ci/check_msrv.sh <crate>
```

さらに、変異を1つずつ入れた使い捨てのブランチ3本からmasterへのプルリクエスト（14番、15番、16番）を開き、継続的インテグレーション（CI）のジョブ`msrv-minase-core`と`msrv-minase`の結果を読んだ。プルリクエストはマージせずに閉じ、ブランチを削除した。
フェーズ2の3つの変異の差分は、[msrv-m1.patch](lint-reasons-msrv-and-trainer-unsafe-mutations/msrv-m1.patch)、[msrv-m2.patch](lint-reasons-msrv-and-trainer-unsafe-mutations/msrv-m2.patch)、および[msrv-m3.patch](lint-reasons-msrv-and-trainer-unsafe-mutations/msrv-m3.patch)にある。

テストの名前と件数は、表を直す前後のそれぞれで次のコマンドを実行して比べた。

```console
cargo test -p minase-core --lib -- --list --format terse
cargo test -p minase-core --lib
```

## エンジン

対象は、ブランチ`lint-reasons-msrv-and-trainer-unsafe`のコミット`512cd41d`（フェーズ1）、`08a20520`（フェーズ2）、および`e1231bdd`（フェーズ3）である。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

手元の確認には、作業用の計算機（Intel Core Ultra 7 265KF、20コア20スレッド）、rustc 1.100.0（`0ef1bc386` 2026-11-09）、およびclippy 0.1.100を使った。
CIの確認は、GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機）で行った。

## 結果

### フェーズ1（抑制の理由）

変異は、`minase`と`minase-trainer`のそれぞれの実行ファイルの`main`に入れた。4種類目の変異だけは、`minase`の、フィーチャ`invariants`が無効のときにだけコンパイルされる関数に入れた。

| 変異 | 対象 | 終了コード | 失敗したlint |
|---|---|---:|---|
| 理由のない`#[allow(clippy::too_many_arguments)]`を足す | `-p minase --bins` | 101 | `clippy::allow_attributes_without_reason`と`clippy::allow_attributes` |
| 同上 | `-p minase-trainer --bins` | 101 | 同上 |
| 理由つきの外側の`#[allow(clippy::too_many_arguments, reason = "…")]`を足す | `-p minase --bins` | 101 | `clippy::allow_attributes` |
| 同上 | `-p minase-trainer --bins` | 101 | `clippy::allow_attributes` |
| 発火しない`#[expect(dead_code, reason = "…")]`を足す | `-p minase --bins` | 101 | `unfulfilled_lint_expectations` |
| 同上 | `-p minase-trainer --bins` | 101 | `unfulfilled_lint_expectations` |
| `#[cfg(not(feature = "invariants"))]`の関数に、発火しない`#[expect]`を足す | `--workspace --lib --bins` | 101 | `unfulfilled_lint_expectations` |
| 同上 | `--workspace --all-targets` | 0 | なし |

最後の2行は、テストのビルドがフィーチャ`invariants`を有効にするので、`--workspace --all-targets`だけではこの関数が検査されないことを示す。これが、検査の構成に`--workspace --lib --bins`を足した理由である。

フェーズ1は探索の係数の表に付いていた抑制の属性も書き換えた。この表を書き換えるコマンド`minase spsa apply`（係数の調整の結果をソースへ反映する）は属性を1行として読み飛ばすので、そのテストも実行した。テストは、既定のビルドと、フィーチャ`tuning`を有効にしたビルドのそれぞれで、12件すべてが成功した。

### フェーズ2（最小対応版の検査）

最小対応版（MSRV）は、各crateが`Cargo.toml`の`rust-version`に宣言した、ビルドできる最小のRustの版である。

表を直す前後で、`minase-core`のライブラリのテストの一覧は363件で一致し、どちらも355件が成功、8件が`#[ignore]`による除外、失敗は0件だった。

| 変異 | 手元の`check_msrv.sh` | CIのプルリクエスト | CIで失敗したジョブと、スクリプトが挙げた構成 |
|---|---|---|---|
| `minase-core`の`#[cfg(not(feature = "invariants"))]`の中で`u32::strict_add`（Rust 1.91.0で安定）を使う | 終了コード1。`--lib`の2構成が`FAILED` | 14番 | `msrv-minase-core`が失敗。`--lib -p minase-core`と`--lib --target wasm32-unknown-unknown -p minase-core`が`FAILED`、`--all-targets`の2構成は`ok`。エラーは`E0658`（`strict_overflow_ops`） |
| `minase`のwasm32でだけコンパイルされる関数で`u32::bit_width`（Rust 1.97.0で安定）を使う | 終了コード1。wasm32の2構成が`FAILED` | 15番 | `msrv-minase`が失敗。`--lib --target wasm32-unknown-unknown --no-default-features -p minase`と、それに`--features embedded-pst-search`を足した構成が`FAILED`、ホストの5構成は`ok`。エラーは`E0658`（`uint_bit_width`） |
| `minase-core`の`rust-version`を消す | 終了コード1 | 16番 | `msrv-minase-core`が失敗。構成を実行する前に`error: minase-core does not declare rust-version`を出した |

3本のプルリクエストのどれでも、変異を入れていない側のMSRVのジョブは成功した。
1つ目の変異が`--all-targets`の構成で検出されないのは、テストのビルドがフィーチャ`invariants`を有効にして、変異を入れた箇所をコンパイルしないからである。
関数の安定化の版は、標準ライブラリの文書の[`u32::strict_add`](https://doc.rust-lang.org/std/primitive.u32.html#method.strict_add)と[`u32::bit_width`](https://doc.rust-lang.org/std/primitive.u32.html#method.bit_width)で確かめた。
変異のない作業ブランチのプルリクエスト（17番）では、2つのMSRVのジョブを含むすべてのジョブが成功した。

### フェーズ3（学習器の`unsafe`）

学習器では、`unsafe`を、`nnue/gpu`、`nnue/layerstack/gpu`、および`nnue/simple/gpu`の3つのモジュールのうち、先頭に`#![expect(unsafe_code, …)]`を書いて許可を明示した7つのファイルにだけ許している。対象はすべて`-p minase-trainer --all-targets`である。

| 変異 | 終了コード | 失敗したlint |
|---|---:|---|
| 3つの`gpu`モジュールの外の`nnue/data/mod.rs`に、`SAFETY:`のコメントつきの`unsafe`ブロックを足す | 101 | `unsafe_code` |
| `gpu`モジュールの中で許可のない`nnue/gpu/ring.rs`に、同じブロックを足す | 101 | `unsafe_code` |
| 許可済みの`nnue/layerstack/gpu/tests.rs`の`unsafe`ブロックから`SAFETY:`のコメントを消す | 101 | `clippy::undocumented_unsafe_blocks` |
| 同じファイルから`unsafe`を含むただ1つの関数を消し、ファイルの先頭の`#![expect(unsafe_code, …)]`を残す | 101 | `unfulfilled_lint_expectations` |

4つ目は設計書が求めた変異ではないが、許可が要らなくなったファイルに許可が残ると検査が失敗することを確かめるために足した。
変異のない状態で、学習器のclippyは成功し、学習器のテストは327件が成功、25件が`#[ignore]`による除外、失敗は0件だった。

## 結論

フェーズ1から3の完了の条件に挙げた変異は、すべて、名前を挙げたlint、構成、または理由で失敗した。
変異のない状態では、同じ検査がすべて成功した。
