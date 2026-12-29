# AlphaZero型探索の学習器は、復号した規則セットがlishogiに一致するMNSDだけを訓練に受け付け、Rustの拡張モジュールで読み、利きの面を拡張モジュールで作り、駒の面と方策のラベルはPythonでバッチごとに作る

## ステータス

承認済み。決定日は2026年12月12日。
[規則の文字列を解釈して`lishogi`と照合していたADR](archive/read-lishogi-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md)を置き換える。

## コンテキスト

強化学習の教師データはMNSD形式で記録され、局面の復元には中将棋の着手の適用と合法手の生成が要るので、PyTorchの学習器はMNSDを単体では読めない。
置き換え前のADRは、PyO3の拡張モジュール`minase_mnsd_reader`で訓練局面を読み、入力の利きの面を拡張モジュールで作り、訓練に受け付ける規則をオンライン対局サイトlishogiの実装に近い規則セット`lishogi`（[競技規則](../rules/chu-shogi.md)第33条第6項）だけにすると定めた。
受け付ける規則を`lishogi`にした理由は、[自己対局と強さの判定の規則のADR](play-self-play-and-judge-trained-networks-under-the-lishogi-rule-set.md)にある。
これらの決定は変えない。

置き換え前のADRは、規則の照合を「ヘッダの規則の文字列を解釈した規則コードの組」で行い、規則の名前`lishogi`と規則コードの列のどちらで書いたファイルも受け付けると定めていた。
MNSDの版4は、ヘッダに規則の文字列を持たず、検証済みの規則セットを5バイトの二進表現で記録する（[規則を二進で記録する決定](record-rule-sets-as-five-binary-bytes-in-chained-game-mnsd-and-mnpt.md)）。
規則コードも廃止した（[規則セットを英語の規則オプションで表す決定](archive/express-rule-sets-as-english-options-over-three-way-exclusive-groups.md)）。
このため、照合の方法を定め直す必要があった。

なお、ネットへの入力である159面だけで次の合法手が決まるのは、成り権の保留を追跡する規則（`promotion:one-move-recovery`、`promotion:zone-with-entry-delay`、`deferred-pawn-last-rank-only`）と、対局の経過によって着手を禁じる反復の規則（`repetition:forbid-any`、`repetition:forbid-fourth`）を、どれも含まない規則セットに限られる（[入力のADR](encode-zero-network-inputs-as-159-planes-with-pseudo-control-from-the-side-to-move.md)）。
`lishogi`はこの5つをどれも含まない。

## 決定

MNSDは、`minase::training::records::Reader`を包むPyO3の拡張モジュール`minase_mnsd_reader`（`tools/train/zero/mnsd_reader/`）で読む。
拡張モジュールは、ヘッダの二進表現を復号した`Rules`が`Rules::LISHOGI`と等しいかを返し、学習器は、教師の種類がモンテカルロ木探索（MCTS）、由来が乱数開始の自己対局、規則が`lishogi`であるファイルだけを訓練に受け付ける。
受け付ける規則は引数で選ばない。
また、リプレイバッファに同じパスのファイル、または基本シードと対局番号の組が同じ対局が2回現れたらエラーとする。

拡張モジュールは、除外の印がなく、価値と方策の候補の両方を記録した項目を訓練局面として選ぶ。
返すのは、局面ごとの盤の駒コード、手番、先獅子の升、価値、対局結果、探索木の根の総訪問回数、方策の候補、および全合法手である。
着手は正準形（移動元、経由升、移動先、成り）の列と局面ごとの区切りの位置で返し、Pythonの`minase_zero.encoding`が方策のラベルに直す。
全合法手は、学習の更新には使わず、最終の重みの診断と固定の検証用データの診断に使う。
入力のうち駒の95面はPythonがバッチごとにGPUの上で作り、利きの64面は拡張モジュールが盤の配列から、推論器と同じRustの関数を呼び出して作る。
拡張モジュールは、学習器の環境定義におけるuvのpath依存としてmaturinでビルドし、PyO3への依存はCargoのフィーチャ`python`を有効にしたときだけ入れる。

## 検討した代案

拡張モジュールが返す正準の文字列を、Pythonの側で`lishogi`の正準の文字列と比べる案は採らなかった。
規則の同一性の判断がRustとPythonの2か所に分かれるうえ、Pythonの側にも178バイトの文字列の定数を持たせる必要が生じる。
拡張モジュールは表示用に正準の文字列も返すが、受け入れの判断には使わない。

受け付ける規則を引数で選べるようにする案、`JCSA`と`lishogi`の両方を受け付ける案、利きの面をPythonで計算する案、利きの面をMNSDに書く案、および159面を拡張モジュールの中で実体化して返す案は、置き換え前のADRと同じ理由で採らなかった。

## 結果

版3のMNSDは拡張モジュールで読めないので、過去の自己対局の教師データを訓練や診断に使うときは、先に版4へ変換する。
学習器の試験が読む固定データ`tools/train/zero/fixtures/zero-selfplay-small.mnsd`は、ヘッダだけを版4に書き換えた（[ファイル形式の一覧](../guides/file-formats.md)）。
`scripts/vast/nnue/generation_chain.py`のように拡張モジュールを使わずにヘッダを直接読む道具は、版番号が4であることと、32バイトの規則欄が`lishogi`を表す固定のバイト列と一致することを確かめる。
探索なしで記録した固定の検証用データを読むとき、拡張モジュールは、その局面で指された手を確率1の候補として、訓練のファイルと同じ形の局面を返す。
成り権の保留を追跡する規則や、着手を禁じる反復の規則を含む規則セットで学習する場合は、入力の面と拡張モジュールの受け入れの検査を変える必要がある。
