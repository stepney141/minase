# 詰み探索は`native`に依存しない反復深さ優先の公開APIとして提供し、USIの`go mate`をスレッド駆動と単一スレッドの双方で`isready`必須として公開する

## ステータス

置き換え済み。決定日は2026年12月10日。[詰み探索は`native`に依存しない上限8,192手の反復深さ優先の公開APIとして提供し、USIの`go mate`をスレッド駆動と単一スレッドの双方で`isready`を必須として公開する](../expose-iterative-mate-search-up-to-8192-plies-across-native-and-wasm-usi-behind-isready.md)によって置き換えられた。

## コンテキスト

`minase`はネイティブのUSIエンジンとしてだけでなく、ブラウザ上でも動作する。そのためにホストOSに依存するコードを`native`フィーチャの下へ分離し（[ホスト依存分離のADR](../gate-host-dependent-code-behind-the-default-native-feature.md)）、ブラウザ上では`wasm32-unknown-unknown`ターゲットの単一スレッドUSIセッション`LocalUsiSession`とJSPI（JavaScript Promise Integration）の一時中断コールバック`yield_to_host`を介して動かす。
ブラウザのJSPIが確保する別スタック（64ビットAndroid版ChromeのV8では既定952 KiB）では、最大手数256手までの深いRust関数再帰を行うとスタック溢れのおそれがある。
あわせて、ワークスペース全体のlintによって`Instant::now`や`thread::sleep`などを用いた直接的な時刻取得と待機処理が禁止されている。また、外部からライブラリとして利用する経路や固定局面集を用いた測定の入口も、本番のUSI経路と一致させる必要があった。
エンジンの開発者は2026年12月10日に、詰み探索の公開範囲、`wasm32-unknown-unknown`対応、および`go mate`における`isready`の要件を決定した（[詰み探索（df-pn）の設計書](../../plans/archived/mate-search.md)）。

## 決定

詰み探索モジュール`minase::search::mate`は`native`フィーチャに依存しない公開APIとして提供し、探索核と検証器はどちらもRustの関数再帰を使わず、ヒープ上の明示的な探索スタック（`Vec`）による反復深さ優先探索で実装する。
ソルバ自身はOSの時計やタイマースレッドを持たず、総訪問数に応じたコールバック呼び出し（4,096訪問ごとに`on_poll`、65,536訪問ごとに`on_progress`）、最大手数（上限256手）、呼び出し元の`AtomicBool`停止フラグ、および引数で渡される`&dyn SearchClock`（時計不要時は`ZeroClock`）だけで動作する。
USIの`go mate`は、スレッド駆動のセッション`run_channel`と単一スレッドの`LocalUsiSession`の双方で提供し、どちらも通常の`go`と同様に`isready`による準備完了を必須とする。また、訪問数の上限を指定する`nodes <N>`と、`checkmate`直前の統計行`info string mate-stats ...`を備えることで、本番と測定の入口を一本化する。

## 検討した代案

エンジンの開発者は次の代案を検討したが、採用しなかった。
詰み探索を`native`フィーチャ限定にする案やクレート内部の非公開モジュールにとどめる案は、ブラウザ対局アプリでの詰み探索と外部ライブラリとしての利用を妨げる。
探索核や検証器を最大256手分の深いRust関数再帰で実装する案は、ブラウザのJSPIスタック上で`yield_to_host`を呼ぶ際にスタック上限へ近づく危険がある。
詰み探索が評価関数を使わないことを理由に`isready`未実行のまま`go mate`を受け付ける案は、USIプロトコルの準備完了を確認する手順の規約を崩す。
固定局面集の測定用に専用の開発用サブコマンド`dev mate`を追加する案は、本番のUSI状態機械と異なる第2の入口を増やすため採らなかった。

## 結果

`minase::search::mate`とUSIの`go mate`はネイティブと`wasm32-unknown-unknown`の双方で同じ探索・検証コードを共有する。release版のwasmバイナリ（Node.js V8のJSPI環境）で深さ256手の探索・途中取消し・`USI_Hash`再設定を実行しても、関数呼び出しの深さは一定に保たれ、線形メモリ上限（`USI_Hash = 32` MiB設定で最大263.94 MiB）の範囲内で完走する。
`go mate`は未準備状態では拒否され、準備完了後は`checkmate <moves>`、`checkmate nomate`、`checkmate timeout`の3種類の応答と直前の`info string mate-stats`行を返す。これにより、開発用サブコマンドを増やさずに固定局面集の測定（[測定記録](../../measurements/mate-search/mate-search-corpus-v1.md)）を再現できる。
