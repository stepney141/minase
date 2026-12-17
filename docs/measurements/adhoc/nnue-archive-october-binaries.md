# 出力部の異なる4本の重みを組み込み、対局前に探索結果を照合した記録

## 目的

[2026年10月16日に学習した4本の重み](../nnue-hidden-layer/nnue-hidden-layer-training.md)を、探索条件をそろえて対局させる準備として、対局用の実行ファイルを4つ作成した。
当時のminase 2.4.0はビルド時に重みを1本だけ組み込む。
そこで、重みごとに出力部の型を指定してビルドし、意図した重みが組み込まれたことを確かめた。
さらに、[同じ重みをファイルから読み込んで探索した記録](direct-screlu-historical-heads.md)と指し手、読み終えた深さ、評価値を照合した。

## コマンドライン

[出力部と着手の比較](direct-screlu-historical-heads.md#コマンドライン)に使った作業ディレクトリ`d`の絶対パスをシェル変数`heads`に設定する。
4本の`nnue.bin`と学習条件の記録は`data/nnue-hidden-layer-train`に置く。
実行ファイルのSHA-256を再現するには、コンパイル時に埋め込まれる日時もそろえる必要がある。
`libmimalloc-sys` 0.1.49が使うメモリ管理ライブラリのコードには、C言語のマクロ`__DATE__`と`__TIME__`がある。
初回の4つの実行ファイルには、いずれも`Dec 17 2026`と`23:15:44`が記録されていた。
環境変数`SOURCE_DATE_EPOCH`に指定する`1797549344`は、Cコンパイラにこの2つの文字列を再現させるための値である。
実際の測定開始時刻はこの値からは分からない。

主作業ツリーのルートから次のコマンドを実行する。
`compute`は測定機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
train=data/nnue-hidden-layer-train
d=$PWD/data/strength-20261213/resume-20261214/october-play
mkdir -p "$d"
mkdir "$d/build1"
cp "$src/nnue-archive-october-binaries/policy.json" "$d/"
(cd "$train" && sha256sum -c "$src/direct-screlu-historical-heads/archive.sha256")
compute env SOURCE_DATE_EPOCH=1797549344 /usr/bin/bash "$src/nnue-archive-october-binaries/build.sh" "$d/build1" "$train"
compute python3 -I "$src/nnue-archive-october-binaries/check.py" "$d/build1" "$heads" "$train"
```

[ビルド手順](nnue-archive-october-binaries/build.sh)では、コミット`bfdb9f4e`のソースを`$d/build1/source`に展開し、重みのSHA-256を確認してから1本ずつ組み込んでビルドする。
[照合用のスクリプト](nnue-archive-october-binaries/check.py)で、[対局条件](nnue-archive-october-binaries/policy.json)に記録した4本のうち、指定した重みだけが実行ファイルに含まれることをバイト列で確かめる。次に各実行ファイルを起動し、探索結果を`$heads`の記録と照合する。

## エンジン

コミット`bfdb9f4eedffb36a84e1fdeaeccd43756a8b697e`のminase 2.4.0を使った。
4つのビルドで変えたのは、探索に使う出力部の型`ActiveHead`と組み込む重みだけである。
4本とも序盤用と終盤用の駒位置表を持ち、盤上に残る駒数に応じて両者を補間する。
表の「補間」は駒位置表以外の非線形部分にもこの方法を使うことを指し、「隠れ層」は出力部に追加した幅16の1段を表す。

| 略号 | 隠れ層 | 補間 | 対局用の実行ファイルのSHA-256 |
|---|---|---|---|
| D0b | なし | なし | `de8a900ee71b0cc6b852686bbaf3f41455f21de25f0d7cd4eaa0449648ed12f9` |
| D2 | なし | あり | `04ac73e6b14e1b72c49facaf1adf7897bae9dae0a7cb1d3356130c912645d067` |
| S1 | あり | なし | `c6387d0c660d3e92210fd9afecc69cac1ec0d700d4a7e5f11e6912f6b68f5522` |
| S2 | あり | あり | `a27df4995560db51fc1e4cdaf94ce0f79b04767b97f9540746c31fd1adf9f9b5` |

## 環境

初回のビルドと再ビルド、探索結果の照合はすべて2026年12月17日に、Intel Core Ultra 7 265KFを搭載した測定機で行った。
環境はLinux x86_64、glibc 2.44、Rust 1.100.0、Python 3.14.10で、CコンパイラにはGCC 16.2.1を使った。

照合する局面は[中将棋エンジンHaChuとの120局](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)から取り出したため、[規則コード](../../rules/chu-shogi.md#第10章ローカルルール)はその対局と同じ`L1,L3,P0,P5,P6,R2,E1,E2`とした。
千日手などを判定できるよう、各局面までの指し手を初手から渡した。
局面ごとに置換表と着手履歴の統計を初期化し、1スレッド、置換表256 MiBで2万ノードまで探索した。

## 結果

手番側の駒得差が3,000点以上だった4,621局面から、乱数の種を6,813,370として重複なしに32局面を選んだ。
さらに、元の調査で評価の差分更新と全再計算の一致などを検査した5局面を加えた。この5局面は無作為に選んだ32局面と重複しなかった。
どの実行ファイルでも、返した指し手と、最後に読み終えた深さとその評価値が37局面すべてで`$heads`の記録と一致した。
読み終える前に探索を打ち切った深さで報告した下限値（`lowerbound`）は照合から除いた。

詰みを表す評価値を返したのは、4つの実行ファイルとも同じ1局面（記録の`index`が9,207）だった。
当時の通信処理の関数`score_text`に合わせ、元の記録から王駒の捕獲までの手数を求め、2を引いて0を下限とし、勝敗の符号を付けて通信上の値と照合した。
王駒とは王将、玉将または太子をいう。ここで確認したのは、記録上の捕獲までの5手が通信時に`mate 3`と表示されることまでである。

日時を指定せずに再ビルドすると、4本とも時刻の文字列が`23:28:21`に変わり、実行ファイルのSHA-256も変わった。
37局面を4本で探索した計148件の結果は初回と一致した。
次に日時の文字列を初回とそろえて再ビルドすると、4本とも実行ファイルが初回と1バイト単位で一致した。

## 結論

対局用の4つの実行ファイルは、選んだ37局面で、重みをファイルから読み込んだときの探索結果を再現した。
棋力を比べる対局には、照合に使った37局面とは別の開始手順を用い、規則セットには`lishogi`を使う。
