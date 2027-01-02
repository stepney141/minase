# ブラウザ版のRustコードをapps/wasm配下の独立したCargoワークスペースに分離し、空のRUSTFLAGSを明示してビルドする

## ステータス

承認済み。決定日は2027年1月1日。

## コンテキスト

ブラウザ版の対局アプリは、エンジンをWebAssembly（以下WASM）にするクレート`minase-wasm-engine`と、合法手の移動先や開始局面の検証を担う規則照会クレート`minase-wasm-rules`を持つ。
どちらも`wasm-bindgen`に依存し、ビルドにはRust `1.100.0`と`wasm32-unknown-unknown`のターゲットを固定した`rust-toolchain.toml`を使う。
これらをルートの仮想ワークスペースの`members`へ加えると、`wasm-bindgen`への依存とツールチェーンの指定が、公開クレートの最小対応Rust版の検査（`minase-core`の1.88と`minase`の1.92）とエンジン本体のCIの対象に入る。
また、リポジトリ直下の`.cargo/config.toml`の`build.rustflags`が指定する`-C target-cpu=native`と`-C llvm-args=-inline-threshold=1000`は、Cargoによる親ディレクトリの探索を通じて`apps/wasm`のビルドにも適用される。
前者はWASMのビルドでは意味を持たず、後者は統合前のリポジトリで公開していたビルドにはなかった条件である。
Cargo 1.100.0と1.101.0で確かめたところ、`apps/wasm/.cargo/config.toml`に`[target.wasm32-unknown-unknown] rustflags = []`を置いても、空の配列は未指定として扱われ、親の`build.rustflags`がそのまま使われた。
デスクトップアプリについて同じ2つの問題を扱った決定は、[デスクトップアプリのワークスペース分離のADR](isolate-the-desktop-app-in-a-separate-cargo-workspace-under-apps-desktop.md)にある。

## 決定

`apps/wasm/Cargo.toml`に独立した`[workspace]`を定義し、`apps/wasm/Cargo.lock`と`apps/wasm/rust-toolchain.toml`を置いて、ルートの`Cargo.toml`の`exclude`に`apps/wasm`を加える。
`apps/wasm`のクレートは、`crates/minase`を[ホスト依存機能を外した構成](gate-host-dependent-code-behind-the-default-native-feature.md)（`default-features = false`）にして、`crates/minase-core`とともにリポジトリ内のパスで参照する。
`CARGO_ENCODED_RUSTFLAGS`は`RUSTFLAGS`より優先されるので、WASMのビルドを行うスクリプトとCIは、この変数が空文字列での定義を含めて未設定であることを先に検査する。
そのうえで`RUSTFLAGS=""`を明示し、作業ディレクトリを`apps/wasm`にしてcargoを呼ぶ。

## 検討した代案

ルートの仮想ワークスペースの`members`へWASMのクレートを加える案は、上記のとおり最小対応Rust版の検査とエンジン本体のCIを巻き込むため採らなかった。

`apps/wasm/.cargo/config.toml`に空の`rustflags`を置く案は、上記のとおり親の設定を打ち消さないため採らなかった。

`-C llvm-args=-inline-threshold=1000`をWASMのビルドにも付ける案は、バイナリの大きさと探索の速度に影響し得る条件を、検証なしに公開ビルドへ加えることになるため採らなかった。

エンジンをcrates.ioの公開済みの版に固定したままブラウザ版を移し、後から追従する案は、移行前の規則コード用の画面部品とテストをminaseのリポジトリへ一度持ち込んで直後に捨てることになるため採らなかった。

## 結果

エンジン本体のビルド、テスト、最小対応Rust版の検査、および探索結果が変わらないことの検査は、`apps/wasm`の影響を受けない。
一方で、`crates/`だけを走査する静的検査（`check_cfg_test.py`など）は`apps/wasm`を検査しないので、本番コードに`test`を条件に含む`cfg`を置かない規約は人手で守る。
`apps/wasm`のワークフローは、`scripts/ci/check_workflow_tests.py`の対象へ明示的に加える。
`crates/minase-core`の版や依存を変えたときは`apps/desktop/src-tauri/Cargo.lock`と`apps/wasm/Cargo.lock`を、`crates/minase`の版や依存を変えたときは`apps/wasm/Cargo.lock`を更新しなければ、`--locked`を付けたビルドが失敗する。
