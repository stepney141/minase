# 宣言した最小対応版での構成ごとの検査（フェーズ0）

## 目的

[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)のフェーズ0の(3)として、`minase-core`をRust 1.88で、`minase`をRust 1.92で、設計書の「項目2の検査の構成」節の各構成のとおりに検査し、現在のコードと`Cargo.lock`の依存の組が宣言した最小対応版（MSRV）でビルドできるかを確かめる。

## コマンドライン

測定は2026年12月9日に行った。
ツールチェーンは、`<版>`に`1.88`と`1.92`を指定して、`rustup toolchain install <版> --profile minimal`と`rustup target add wasm32-unknown-unknown --toolchain <版>`で導入した。
各構成は、作業ブランチ`lint-reasons-msrv-and-trainer-unsafe`の変更していないソースに対して、次の形で実行した。`<構成の引数>`は、「結果」節の表の引数に`-p <crate>`を足したものである。

```console
RUSTFLAGS='-C target-cpu=x86-64' cargo +<版> check -j 3 --locked <構成の引数>
RUSTFLAGS='-C llvm-args=-inline-threshold=1000' cargo +<版> check -j 3 --locked <wasm32の構成の引数>
```

`RUSTFLAGS`は、リポジトリの`.cargo/config.toml`が指定する`target-cpu=native`を上書きして、既存のCIのジョブと条件を揃えるために指定した。`RUSTFLAGS`より優先される`CARGO_ENCODED_RUSTFLAGS`は設定していない。

## エンジン

検査の対象は、ブランチ`lint-reasons-msrv-and-trainer-unsafe`のコミット`9980d295`であり、この時点のmasterと同じである。
ビルドの検査だけで対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

測定に使った計算機は、作業機（Intel Core Ultra 7 265KF、20コア20スレッド）である。
使ったツールチェーンは`rustc 1.88.0 (6b00bc388 2025-06-23)`と`rustc 1.92.0 (ded5c06cf 2025-12-08)`である。
ビルドは`CARGO_TARGET_DIR=/tmp/minase-plans/f0/target`で行い、すべての構成で同じディレクトリを使い回したので、表の所要時間はキャッシュのない状態で測った時間ではない。

## 結果

| crate | 版 | 構成の引数（`-p <crate>`は全行に共通） | 終了コード | 秒 |
|---|---|---|---:|---:|
| `minase-core` | 1.88 | `--lib` | 0 | 0.558 |
| `minase-core` | 1.88 | `--all-targets` | 101 | 2.517 |
| `minase-core` | 1.88 | `--all-targets --all-features` | 101 | 1.444 |
| `minase-core` | 1.88 | `--lib --target wasm32-unknown-unknown` | 0 | 0.363 |
| `minase` | 1.92 | `--lib --bins` | 0 | 9.313 |
| `minase` | 1.92 | `--all-targets` | 0 | 7.408 |
| `minase` | 1.92 | `--all-targets --all-features` | 0 | 7.157 |
| `minase` | 1.92 | `--lib --no-default-features` | 0 | 0.835 |
| `minase` | 1.92 | `--lib --no-default-features --features embedded-pst-search` | 0 | 0.820 |
| `minase` | 1.92 | `--lib --target wasm32-unknown-unknown --no-default-features` | 0 | 4.633 |
| `minase` | 1.92 | `--lib --target wasm32-unknown-unknown --no-default-features --features embedded-pst-search` | 0 | 13.101 |

失敗した2つの構成では、どちらも`minase-core`のライブラリのユニットテストの定数評価で、エラー`E0080`が9件出た。
`crates/minase-core/src/movegen/tests/relations/witnesses.rs`の9つの`const`の表（`WL1`、`WL2`、`WL3_WITH_RECORD`、`WP1`、`ABSOLUTE`、`L_G`、`L_H`、`P_C`、`P_D`）は、`OnceLock`を持つ`static Fixture`への参照を配列に並べている。
Rust 1.88は、これらの参照を`encountered reference to mutable memory in const`として拒否した。
依存のcrateの`rust-version`による失敗ではなく、`minase-core`の、開発用の依存とテストを含まない構成（`--lib`とwasm32）は通った。

## 結論

宣言した版で通らないのは、`minase-core`の全ターゲットの2つの構成だけであり、原因は2026年12月3日に足したテストのコードの9つの`const`の表である。
2026年12月9日の利用者の決定により、`rust-version`と依存は変えず、フェーズ2でこの9つの表を`const`から`static`に直して、同じ2つの構成が通ることを確かめる。
