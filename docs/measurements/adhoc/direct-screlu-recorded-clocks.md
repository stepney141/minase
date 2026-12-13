# 対局中の残り時間を与えて探索係数の影響を確かめる

## 目的

v2.6.0の後に再学習し、駒の位置の点数を勝敗に合わせて直した[補正版の評価関数](direct-screlu-correction-and-piece-removal.md)で、対局中の局面と残り時間を再現した。
時間配分の係数を固定して探索係数だけを現行の値からv2.6.0の値に替えると、どの深さから探索に違いが出て最善手がどれだけ変わるかを調べた。

## コマンドライン

次のコマンドで各局面の探索結果を`co-clock.jsonl`に出力し、探索の深さと最善手を集計する。
[再現用スクリプト](direct-screlu-recorded-clocks/at_clock.py)は、[v2.6.0と現行版の探索係数を読み取る処理](direct-screlu-search-activation/activation.py)と、[対局の残り時間を更新する処理](../../../scripts/match/clock_budget_stats.py)を使う。
以下のコマンドは、対局の記録と重みファイルを置いた主作業ツリーのルートで実行する。
`out`は[最初の比較](direct-screlu-depth-by-search-parameters.md)で`tuning`機能を有効にしたビルド先である。

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-evaluation/docs/measurements/adhoc
script="$base/direct-screlu-recorded-clocks/at_clock.py"
exe="$out/release/minase"
net=$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
taskset -c 3 python3 -I -u "$script" measure "$exe" \
  "$base/direct-screlu-search-activation/activation.py" "$net" \
  direct-screlu-evaluation-corrected-stc direct-screlu-evaluation-corrected-ltc > co-clock.jsonl
python3 -I "$script" summarize co-clock.jsonl
```

## エンジン

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`で起動時に探索係数を指定できる`tuning`機能を有効にした。
実行ファイルのSHA-256は`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、重みファイルのSHA-256は`d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451`である。
[前の診断](direct-screlu-search-activation.md)と同じく、時間管理の18項目と`FmScale`は固定した。
全104項目からこれらを除いた85項目のうち、v2.6.0と現行版で値が異なる83項目だけを変更した。
各探索ではプロセスを新たに起動し、スレッド数を1、置換表の容量を256 MBに設定した。

### 局面と持ち時間

規則セットは`lishogi`とし、[短時間対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md)と[長時間対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)から、それぞれ最初の8ペアを取った。
先後を入れ替えた各2局について、開始手順の後に補正版の手番を数えて35手目と101手目の直前を選び、各条件で32局面を得た。
両者が実際に使った時間と加算時間から各手番の持ち時間を復元し、加算時間とともにエンジンに与えた。
棋譜を再生して局面を作るため、それ以前の手番の探索結果は置換表に残らない。

## 環境

2026年12月13日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）を搭載した作業機で、実行する論理コアを3に固定して測った。
ほかの対局やビルドを並行して行わなかった。
測定のばらつきと係数の影響を区別するため、各局面で現行版とv2.6.0の係数を2回ずつ試した。
奇数番目の局面は現行版、v2.6.0、v2.6.0、現行版の順、偶数番目は逆にv2.6.0、現行版、現行版、v2.6.0の順で実行した。

## 結果

予定した64局面すべてで4回ずつ探索し、256回とも停止理由は`soft`だった。
これは目標時間に達し、次の深さの探索に進まずに終えたことを示す。
比較には4回とも完了した反復を使い、実行のたびに変わる探索速度と経過時間を除いて、深さごとに評価値、探索局面数、最善応手列を照合した。
同じ係数での2回が一致している間に、係数の違いによる差が初めて出た深さを調べた。

短時間と長時間のどちらでも、32局面すべてで深さ1から評価値が変わった。
深さ1で探索局面数も変わったのは短時間で17局面、長時間で21局面であり、最善応手列が変わったのは短時間で1局面、長時間で0局面だった。
深さ1の出力は、同じ係数での2回がどの局面でも一致した。

各局面で最終的に選んだ手も、同じ係数での2回はすべて一致した。
異なる係数での1回目同士と2回目同士を比較すると、短時間では64回中28回、長時間では64回中26回の違いがあった。
表では最善手の違いを局面単位で数えた。
深さは最後まで読み終えた反復について、各条件で64回の平均を示した。

| 持ち時間と1手ごとの加算 | 最善手が変わった局面数 | 現行の係数での平均深さ（手） | v2.6.0の係数での平均深さ（手） |
| --- | ---: | ---: | ---: |
| 10秒、0.1秒 | 14/32 | 18.06 | 19.61 |
| 60秒、0.2秒 | 13/32 | 20.72 | 23.00 |

作業機に保存した`co-clock.jsonl`のSHA-256は`d3f7fd57a98a8dde1956c6b501a1cad2324b14c8e3d244abc7ef06d2287cff8e`である。

## 結論

補正版の重みを使い、対局中の残り時間を与えても、探索係数を替えるとどちらの持ち時間でも約4割の局面で最善手が変わった。
v2.6.0の係数では短時間で平均1.55手、長時間で平均2.28手深くまで読んだが、各深さで調べる手も変わる。
係数が勝敗に及ぼす影響は、同じ重みで対局して調べる必要がある。
