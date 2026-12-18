# 補正前の重みと自己対局記録から2種類の補正版を再現する

## 目的

ここで扱う補正は、対局結果への回帰で序中盤の駒位置表に加える点数を求めるものである。
一方の版は升ごとに補正し、もう一方の版は未成の龍馬に限って全升で補正量をそろえる。
[龍馬の補正量をそろえた重みの復元手順](direct-screlu-piece-selection.md)では、すでに補正を施した重みと、決定済みの龍馬の補正量を読み込む。
この2つを入力から外し、補正前の重みと当時の自己対局データだけから、[元の補正版](../nnue-outcome-regression/nnue-outcome-regression-fit.md)と[龍馬の補正量をそろえた版](direct-screlu-dragon-horse.md)を再現できるか確かめた。

## コマンドライン

### 保存した係数と度数を使う

[回帰係数](direct-screlu-outcome-replay/fit.json)と[龍馬の配置の度数](direct-screlu-outcome-replay/counts.json)をこの記録に添えた。
これらを使えば、教師データと対局記録がなくても、[補正前の重みから両方の重みファイルを作れる](direct-screlu-outcome-replay/rebuild.py)。
履歴に`c077d554`を含み、この記録が置かれたリポジトリのルートで次のコマンドを実行する。
作業機ではメモリ使用量を制限するために`compute`を使った。
ほかの環境では`compute`を省いて`python3`で実行できる。

```bash
set -euo pipefail
m=docs/measurements
src=$m/adhoc/direct-screlu-outcome-replay
conv=$m/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py
d=$(mktemp -d)
compute python3 -I "$src/rebuild.py" "$src/fit.json" "$src/counts.json" "$conv" "$d"
sha256sum "$d"/*.bin
```

`rebuild.py`は旧形式の重みを組み立て、[重みの変換処理](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py)で現行エンジンが読める形式に変換する。
ファイル名は重み全体のSHA-256に拡張子`.bin`を付けたものである。

### 教師と棋譜からやり直す

復元に必要な回帰係数と度数は別々の自己対局から求める。
まず[教師30ファイル](direct-screlu-outcome-replay/teachers.sha256)を用意する。
[教師の生成記録](../nnue-lr-schedule/nnue-lr-schedule-training.md#教師データの生成)に従い、コミット`31c2a465`から生成したものである。
[規則コード](../../rules/chu-shogi.md)は`L0,P0,R1,E0`、各ファイルの指定局数は7,500局、1手2万ノードで、4,000手に達した対局は破棄する。
シードは7,100,000から9,900,000まで100,000刻みの29個と10,100,000である。
生成に使ったコマンドを1本分示す。
この再現実験では保存済みの教師を使い、生成はやり直していない。

```bash
set -euo pipefail
test "$(git rev-parse HEAD)" = 31c2a465820007fe0136471cc5d239bd7202f8a1
test -z "$(git status --porcelain)"
compute cargo build --locked --release -p minase
compute target/release/minase data selfplay generate --output ../generated-7100000.bin \
  --seed 7100000 --games 7500 --nodes 20000 --random-moves 0 --concurrency 12 \
  --max-ply 4000 --hash-mb 16
```

龍馬の配置を数えるには[補正前の重みを基準側に置いた長時間対局](../nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)を使った。
次の例は主作業ツリーのルートで実行する。
`m`には、この記録が置かれた作業ツリーの`docs/measurements`を指定する。
教師は`data/nnue-lr-schedule-gen`に、対局記録は`data/matches`に置いた。
保存した棋譜がなくても、回帰だけの照合は`cmp`の1行目までで行える。

```bash
set -euo pipefail
export LC_ALL=C
m=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements
src=$m/adhoc/direct-screlu-outcome-replay
conv=$m/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py
d=$(mktemp -d)
mkdir "$d/old"
git archive c077d5545f526b19c611c4626fbc436fb09f3dde .cargo Cargo.lock Cargo.toml crates \
  | tar -xf - -C "$d/old"
(cd "$d/old" && compute cargo build --locked --release -p minase-trainer)
compute sha256sum --check "$src/teachers.sha256"
inputs=(data/nnue-lr-schedule-gen/generated-*.bin)
test "${#inputs[@]}" = 30
compute "$d/old/target/release/minase-trainer" nnue fit-linear \
  --base "$d/old/crates/minase/nets/nnue.bin" --data "${inputs[@]}" \
  --tau 10 20 40 80 --seed 20261103 --output-dir "$d/fit" --threads 3
python3 -I "$src/extract.py" "$d/fit/summary.json" "$d/fit.json"
cmp "$d/fit.json" "$src/fit.json"
compute python3 -I "$src/census.py" \
  data/matches/nnue-material-linear-init-noninferiority-ltc.tar.zst "$d/counts.json"
cmp "$d/counts.json" "$src/counts.json"
compute python3 -I "$src/rebuild.py" "$d/fit.json" "$d/counts.json" "$conv" "$d"
```

[係数の抜き出し](direct-screlu-outcome-replay/extract.py)では回帰の条件や係数など、重みを復元するための項目を保存する。
[龍馬の集計](direct-screlu-outcome-replay/census.py)では元の圧縮ファイルのSHA-256を検査する。
このコマンドは保存済みの棋譜用で、新たに指し直した棋譜の照合には使えない。

## エンジン

回帰用の旧学習器は`c077d554`からビルドした。
補正前の重みは同じコミットの`crates/minase/nets/nnue.bin`で、ファイル全体のSHA-256は`5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed`である。
龍馬の配置は基準側（`6d47da2a`）について数えた。
新たな対局は行っていない。

## 環境

2026年12月18日に、Intel Core Ultra 7 265KF（20コア）とメモリ30.9 GiBを搭載した作業機whitebaseで、Rust 1.100.0とPython 3.14.10を使った。
教師を読み込むスレッド数は当時の12スレッドから3スレッドに減らした。
回帰計算は当時も今回も1スレッドで行った。
再実行はほかの対局と並行したため、速度の比較はしない。

## 結果

教師30ファイルには222,636局、103,616,325局面の記録があった。
[旧学習器の手順](../../plans/archived/nnue-outcome-regression.md)に従い、各局の60〜159手で補正前の評価値の絶対値が3,000点未満の局面を最大5個選んだ。
選んだ局面が1つもない17,353局を除き、1局の重みを1とし、局面ごとの損失は局内で平均した。
訓練には175,415局、正則化の強さの選択には19,597局、判定には10,271局を使った。

12段を7区分、12筋を6区分にまとめ、21種類の駒ごとに13個、合計273個の回帰係数を求めた。
係数の事前分布とした正規分布の標準偏差（`--tau`）を10、20、40、80点から選ぶと、当時と同じ80点になった。
再実行直後の`summary.json`は、ファイルのパスを除く全項目が当時のものと一致した。
判定用の対局で求めた二値交差エントロピーは補正前の0.644788338から補正後の0.637695343に下がった。
旧形式で書いた補正版も当時のファイルとバイト単位で一致した。

龍馬については、過去に保存した1,622ペアの3,244局すべてについて、開始手順を含む20手目から96手目まで4手ごとに、未成のまま残っていれば持ち主から見た位置を数えた。
ペア番号は1〜1,626で、1,616、1,622、1,624、1,625は保存されていない。
20〜56手目の63,650回と60〜96手目の62,803回について、144升それぞれの度数が[当時の配置の集計](piece-placement-census.md)と一致した。

段と筋の係数を足し、8倍して最近接の整数に丸めた。
ちょうど中間なら偶数を選んだ。
龍馬について、この整数に各升の度数を掛けて合計すると146,568,187になった。
度数の合計126,453で割って同じ方法で丸めると1,159であり、1点を8単位とするため144.875点に当たる。
駒位置表で全升に同じ値を加えるのはこの補正分だけで、補正前にあった升ごとの違いは残した。

| 現行エンジン向けに変換した重み | ファイル全体のSHA-256 |
|---|---|
| 元の補正版 | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 未成の龍馬の補正量をそろえた版 | `546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7` |

## 結論

補正前の重み、回帰用の教師、龍馬の配置を数えた棋譜から、対局に使った2つの重みがどちらもバイト単位で再現できた。
この記録に添えた係数と度数は、今回の重みを再現するためのものである。
別の重みに補正を施すときは、補正量を改めて推定し、[世代によって補正の効果が逆になった例](../nnue-standard-recipe/nnue-standard-recipe-fit-stc.md)も踏まえて棋力を確認する必要がある。
