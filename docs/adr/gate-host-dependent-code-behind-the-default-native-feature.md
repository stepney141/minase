# ホストに依存するクレートとモジュールを、既定のフィーチャnativeの下に置く

## ステータス

承認済み。決定日は2026年11月29日。

## コンテキスト

[ブラウザ内で動く対局アプリの設計書](../plans/archived/browser-wasm-app.md)で、minaseのライブラリを `wasm32-unknown-unknown` 向けにビルドし、ブラウザのWeb Workerの上で1スレッドで動かすことになった。このターゲットでは、`std::thread::spawn` と `std::time::Instant::now` が実行時にpanicし、`std::fs` は常にエラーを返す。
minaseのライブラリのビルドには、`fs2`、`mimalloc`（Cのビルドが要る）、`clap`、`ort`（ONNX Runtime）、`procfs`（Linux限定）、および `serde_json` が入っていた。PV-MCTSと推論（`nn`、`search/mcts`）、対局ハーネス、教師データの生成、および実行ファイルだけが使う開発用の診断も、これらに依存していた。
αβ探索は `Threads=1` でも探索を8 MiBのスタックのスレッドで動かし、時計は `Instant` を使い、USIの入力はチャネルで待っていた。

## 決定

ホストに依存するクレート（`fs2`、`mimalloc`、`clap`、`ort`、`procfs`、`serde_json`）を任意の依存にし、既定のフィーチャ `native` で有効にする。PV-MCTSと推論、対局ハーネス、教師データの生成、統計、CECP、および開発用の診断も `native` の下に置き、実行ファイルと、それらを使う結合試験には `required-features = ["native"]` を付ける。
A型NNUE、αβ探索、およびUSIはフィーチャなしで常にコンパイルする。ブラウザ向けには、`native` を外したビルドに、スレッドを使わない探索の入口 `minase::search::search_on_current_thread` と、行単位で駆動するUSIの入口 `minase::protocol::usi::local::LocalUsiSession` を置く。時計は公開のトレイト `SearchClock` で外から与える。
nativeの経路は、`Threads=1` を含めて従来どおり探索をスレッドで動かし、チャネルで入力を待つ。ブラウザ向けの入口はnativeのどの経路からも使わない。CIは `minase-core` と、`native` を外した `minase` のライブラリを `wasm32-unknown-unknown` 向けに検査する。

## 検討した代案

探索の各所に `target_arch = "wasm32"` の分岐を置く案は、nativeで同じ構成を試験できないので採らなかった。フィーチャ `native` を外したビルドは、ホストでも `--no-default-features` を付けた `cargo test` と `cargo clippy` で検査できる。
探索と評価を新しいcrateへ抽出する案は、`pub(crate)` の可視性の境界、診断、および試験を広く変更することになるので採らなかった。
探索のソースをブラウザのアプリのリポジトリへ写す案は、探索の正が2つになるので採らなかった。
ブラウザとJSの接着（wasm-bindgen、Worker）をminaseに置く案は、それらの事情をminaseのワークスペースと `Cargo.lock` に持ち込み、minaseがまだ持たない実行物のリリースの手順をwasmだけ先に作ることになるので採らなかった。エンジンの開発者は、将来minaseから実行物をリリースするときに、wasmも一緒に出す方針を示している。それまでは、接着は `minase-chushogi-wasm` の移しやすい1つのまとまりに置く。

## 結果

`cargo build`、`cargo test`、および実行ファイルの挙動は、既定のフィーチャで従来と変わらない。nativeの探索の結果と速さが変わらないことは、`bench` の局面ごとの一致と速さで確かめた（[フェーズ1](../measurements/browser-wasm-app/phase1-native-regression.md)、[フェーズ2](../measurements/browser-wasm-app/phase2-native-regression.md)）。
ライブラリとして使う側は、`default-features = false` で依存すれば、ホストに依存するクレートを取り込まずに済む。
新しいモジュールがホストに依存するクレートや `std::thread`、`std::time::Instant`、`std::fs` を使う場合は、`native` の下に置くか、ブラウザ向けの入口から呼ばれないことを確かめる必要がある。CIのwasm向けのビルドの検査は、ホストに依存するクレートを `native` の下に置き忘れた場合をコンパイルの時点で検出する。`std` のこれらの関数はwasm向けにもコンパイルできて実行時に失敗するので、ブラウザ向けの入口から呼ばれないことはブラウザでの試験で確かめる。
