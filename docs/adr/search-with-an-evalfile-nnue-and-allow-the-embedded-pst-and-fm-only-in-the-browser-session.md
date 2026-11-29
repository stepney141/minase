# 探索はEvalFileで読んだNNUEを使い、ブラウザ向けのローカルセッションに限って埋め込みのPST＋FMを選べるようにする

## ステータス

承認済み。決定日は2026年11月29日。[探索は、EvalFileで読んだNNUEだけを使い、その構造を読み込みのときに選んで、評価器の列挙型で着手ごとに分岐する](archive/search-with-an-evalfile-nnue-whose-structure-is-chosen-on-load.md)を置き換える。

## コンテキスト

[以前の決定](archive/search-with-an-evalfile-nnue-whose-structure-is-chosen-on-load.md)は、探索が使う評価関数を `EvalFile` で読んだNNUEだけとし、PST単独、PST＋FM（駒と升ごとの点数表に2駒の組の補正を足す評価関数）、および駒得評価v0のコードを比較用に残して探索からは呼ばないとした。

[ブラウザ内で動く対局アプリの設計書](../plans/archived/browser-wasm-app.md)で、minaseをwasmにしてブラウザの中だけで動かす静的な対局アプリ `minase-chushogi-wasm` を作ることになった。利用者は2026年11月25日に、このアプリでA型NNUEに加えて、2026年10月12日まで探索の既定だったPST＋FMも選べるようにすると決めた。ブラウザでは、NNUEの重みのファイル（ネット）を取得しないで済む評価関数があれば、数MBのネットを転送せずに対局を始められる。

minaseに埋め込まれている重みのファイル `nets/pst.bin` は、[ファイル形式](../../crates/minase/src/eval/pst/format.rs)の式でFMの次元を32としたときのファイル長930,548バイトと一致するので、PSTだけでなくFMの重みも含む。PST＋FMは駒の数に応じた序中盤と終盤の点数の補間とFMを持つので、A型NNUEの駒と升の点数の部分には変換できない。

## 決定

nativeの探索が使う評価関数は、以前の決定のとおり `EvalFile` で読んだNNUEだけとし、ネットの読み込み、構造の選択、および読み込みに失敗したときの停止も変えない。
ブラウザ向けのスレッドを使わないUSIの入口 `minase::protocol::usi::local::LocalUsiSession` に限り、構築のときに評価源として埋め込みのPST＋FMを選べるようにする。評価源は、探索が使う評価関数と重みの組であり、NNUEのファイルかPST＋FMのどちらかである。
PST＋FMの評価源は既定で無効のフィーチャ `embedded-pst-search` の下に置き、nativeの実行ファイルはこのフィーチャを有効にしない。PST＋FMは、`EvalFile` に特別な値を渡して選ぶ方式にせず、ネットの読み込みに失敗したときの代わりにもしない。
探索の評価器 `SearchEvaluator` は、評価源の列挙子を着手、null move、および評価のたびに照合する以前の方式を保ち、PST＋FMの差分更新には既存の `PstAccumulator` を、駒を取らない手（静かな手）の並べ替えで履歴の値が並んだときの順序決めには `Pst::quiet_move_pst_delta` を使う。

## 検討した代案

PST＋FMをnativeのUSIオプションで選べるようにする案は、CLI、CECP、教師生成、および対局比較の「どの評価で測ったか」の契約まで変わるので採らなかった。評価関数の比較はコミット対コミットの対局で行う方針も保つ。
NNUE用とPST＋FM用でwasmを分ける案は、成果物と検証が2組になるので採らなかった。
PST＋FMをA型NNUEの形式に変換して、NNUEの評価器だけで扱う案は、補間とFMを表せないので採らなかった。
FMを除いたPST単独を使う案は、埋め込みファイルの一部を捨てた、過去に探索の既定だったことのない別の評価関数になるので採らなかった。

## 結果

PST＋FMの評価源は `crates/minase/src/eval/search.rs` に、ローカルセッションでの選び方は `crates/minase/src/protocol/usi/local.rs` のdocコメントにある。フィーチャを有効にしないビルドでは列挙子が消えるので、nativeの探索の生成コードと結果は変わらない。フェーズ2で、nativeの `bench` の局面ごとの一致と速さを確かめた（[測定記録](../measurements/browser-wasm-app/phase2-native-regression.md)）。
PST＋FMのセッションは、`isready` でネットのSHA-256を報告しない。NNUEの内訳を表示する診断コマンド `eval` はエラーを返す。
探索の駒の価値は、[v0の駒得表から取るADR](take-search-piece-values-from-the-v0-material-table.md)のとおり、評価関数によらず変えない。
