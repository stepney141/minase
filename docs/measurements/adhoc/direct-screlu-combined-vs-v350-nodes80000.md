# direct-screlu-combined-vs-v350-nodes80000

## 目的

[公開版との短時間の比較](direct-screlu-combined-vs-v350-stc.md)では、補正版の評価関数と探索係数83項目を組み合わせた候補と、基準となる公開版v3.5.0の持ち時間をそろえた。
今回は両者とも、1手に読む局面数を8万局面（8万ノード）までとした。
持ち時間をそろえた対局と[1手2万ノードの対局](direct-screlu-combined-vs-v350-nodes20000.md)に使った開始手順200通りを使い、探索の上限を変えると棋力差がどう変わるかを調べた。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のコミットを参照できるようにして、以下のコマンドはすべて元のリポジトリのルートから実行する。`EvalFile`の絶対パスは各自の環境に合わせる。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-combined-vs-v350-nodes80000
test ! -e data/matches/direct-screlu-combined-vs-v350-nodes80000.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 15-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-combined-vs-v350-nodes80000 --seed 6813016000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --baseline commit:6ba7768bb61be2efd4833bc8707cde1baa047abe \
  --baseline-option EvalFile=/home/stepney141/board-games/minase/data/strength-20261213/networks/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi \
  --each nodes=80000 \
  --concurrency 4 \
  elo --pairs 200 >data/matches/direct-screlu-combined-vs-v350-nodes80000.log 2>&1
```

集計用のスクリプトは`direct-screlu-search-coefficients`の作業ツリーに置いた。
次の2つのスクリプトには、対局実行器が保存した各ペアの記録を使う。
得点と駒の配置の集計には[`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)と[駒配置の参照分布](piece-placement-census.md)を用いた。
ペアごとの得点率と探索量を比較する[`effort.py`](direct-screlu-combined-vs-v350-nodes20000/effort.py)では、[ほかの対局で使った`compare.py`](direct-screlu-corrected-vs-gen3-nodes20000/compare.py)と同じ方法で勝敗を得点に換算した。
この集計を「持ち時間をそろえた対局との比較」と「探索の深さと処理時間」に示した。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-combined-vs-v350-nodes80000 200
compute python3 -I "$src/direct-screlu-combined-vs-v350-nodes20000/effort.py" \
  "$src/direct-screlu-corrected-vs-gen3-nodes20000" \
  data/matches/direct-screlu-combined-vs-v350-stc \
  data/matches/direct-screlu-combined-vs-v350-nodes80000 80000
```

次のコマンドでは、[2万ノードでの対局](direct-screlu-combined-vs-v350-nodes20000.md)と今回の対局の間で、各ペアの開始手順、先後、乱数のシードを照合し、得点率の差を求めた。
差の平均に標準誤差の1.96倍を足し引きして近似95%信頼区間を求めた。

```bash
compute python3 -I - "$src/direct-screlu-corrected-vs-gen3-nodes20000/compare.py" \
    "data/matches/direct-screlu-combined-vs-v350-nodes80000" "data/matches/direct-screlu-combined-vs-v350-nodes20000" <<'PY'
"""Compare play at 80000 and 20000 nodes on the same ordered openings."""
import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import mean, stdev

scoring = runpy.run_path(sys.argv[1])
folders = [Path(p) for p in sys.argv[2:]]
load = scoring["load"]
spec = [load(p / "manifest.json") for p in folders]
for m, nodes, slots in zip(spec, (80000, 20000), (4, 1), strict=True):
    assert m.pop("concurrency") == slots
    for role in scoring["ROLES"]:
        assert m[role].pop("limit") == dict(kind="fixed", nodes=nodes, depth=None)
assert spec[0] == spec[1] and spec[0]["mode"] == {"kind":"elo"}
rows, excluded = [], []
for i in range(1, 201):
    a, b = [load(p / "pairs" / f"{i:020d}.json") for p in folders]
    assert a["pair_number"] == b["pair_number"] == i
    assert a["opening"] == b["opening"] and a["pair_seed"] == b["pair_seed"]
    for x, y in zip(a["games"], b["games"], strict=True):
        for k in ("candidate_color", "candidate_seed", "baseline_seed"):
            assert x[k] == y[k]
    if a["category"] is None or b["category"] is None:
        excluded.append(i)
    else:
        rows.append((scoring["score"](a), scoring["score"](b)))
diff = [x-y for x,y in rows]
d = mean(diff)
h = 1.96*stdev(diff)/sqrt(len(diff))
print(json.dumps(dict(pairs=len(diff),excluded=excluded,means=list(map(mean,zip(*rows,strict=True))),
                      difference=d,interval=[d-h,d+h])))
PY
```

駒の働きを再集計するには、[駒の進路と攻守の調査](direct-screlu-piece-mobility.md#コマンドライン)のコマンドを`events.py`まで実行する。
`runs`には`direct-screlu-combined-vs-v350-nodes80000`だけを指定し、`comparisons`には同じ名前を等号で結んだものを1つ指定する。

## エンジン

[補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は、旧系列の評価関数に序中盤の駒の点数を調整する項を加えたものである。
候補では補正版の重みと[判定を通過した探索係数83項目](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を組み合わせた。
基準には公開版v3.5.0の探索係数と[第3世代の重み](direct-screlu-generation-matches.md)を使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | `6ba7768bb61be2efd4833bc8707cde1baa047abe` | `d345ffc9c9225ed851eb06dca79b168ab448e85298900a06360a629ec21f80cf` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局に割り当てたCPUの番号は15〜18で、同時に最大4局を進めた。
両者とも1スレッド、置換表256 MiBとし、相手の手番での先読みと投了を無効にした。
持ち時間は設けず、1手に探索する局面数の上限を両者とも8万ノードとした。
開始手順の生成に使う乱数の基本シードを`6813016000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
各ペアの2局のうち一方でも4,096手で打ち切られた場合は、両局とも勝敗の集計から除く。

ほかのコアでは持ち時間制の対局、特定の局面からの対局、評価関数を検証するための局面の集計を並行して実行した。
各ペアを保存したときのメモリ不足による処理の停滞率（`/proc/pressure/memory`の`some avg10`）は200回のうち14回で0.00%を上回り、最大3.18%だった。
この値は作業機全体のもので、対局中のエンジンが待たされた時間の割合を直接示すものではない。
同じ200回の観測で、Linuxの`MemAvailable`が示す利用可能なメモリの推定値は最小で9.35 GiBだった。
同時に進める対局数は持ち時間制では最大10局、今回は最大4局と異なるため、両条件で処理速度は比べない。

## 結果

検算のため各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が対局実行器の終了時の出力と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点をその対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。
Eloの95%信頼区間は、ペアを単位に求めた[得点率の区間を換算したもの](../../guides/sprt.md#統計的手続き)である。

エンジン異常の内訳には、持ち時間を設けない対局でも対局実行器の集計に従って時間切れの件数も含めた。
このうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
経過時間は対局実行器が報告した`active_wall_time_ns`を秒に換算した。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 285勝113敗2分、0.7150 |
| ペンタノミアル度数 | `[12, 0, 89, 2, 97]` |
| レーティング差と95%信頼区間 | +159.8 Elo（+125.6〜+197.1 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 5,709.0秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 138 | 62 | 0 | 0.6900 |
| 後手 | 147 | 51 | 2 | 0.7400 |

### 持ち時間をそろえた対局との比較

今回の対局と[持ち時間をそろえた対局](direct-screlu-combined-vs-v350-stc.md)では、開始手順、先手と後手の割り当て、エンジンごとの乱数のシードが200ペアすべてで一致した。
公開版の重みは、持ち時間をそろえた対局ではネットワーク上の共有ストレージから、今回は作業機のローカルディスクから読んだ。ファイル全体のSHA-256が一致することを確認した。
両条件に共通する有効200ペアそれぞれについて、局面数をそろえたときの得点率から持ち時間をそろえたときの得点率を引いた。
差の標本標準偏差をペア数の平方根で割り、その1.96倍を平均の両側に取って近似95%信頼区間を求めた。
同じ持ち時間制の成績を2万ノードと8万ノードの両方と比較した。多重比較の補正はしていない。

| 持ち時間をそろえたときの得点率 | 局面数をそろえたときの得点率 | 差 | 差の95%信頼区間 |
|---:|---:|---:|---:|
| 0.7550 | 0.7150 | −0.0400 | −0.0982〜+0.0182 |

### 探索の深さと処理時間

候補の88,136手と基準の88,051手のうち、どちらも1手を除く全手で局面数の上限に達した。
例外は第115ペア第2局の最後の2手である。開始手順12手を含め、515手目の基準の手（`11g5a`）と、516手目に候補が王駒を取った手（`5g7g`）だけは、探索の深さが先に上限の256手に達した。
どちらも集計に含めた。
探索の深さは、各手で探索を段階的に深くする反復深化のうち、最後に完了した反復での値である。1手あたりのCPU時間は、対局実行器が記録した各局のCPU時間の合計を総着手数で割った値である。

| 役割 | 着手数 | 平均深さ | 1手あたりのCPU時間 |
|---|---:|---:|---:|
| 候補 | 88,136 | 15.54手 | 104.10 ms |
| 基準 | 88,051 | 13.81手 | 118.23 ms |

### 駒の配置

[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含む20〜59手、60〜99手、100〜159手の3区間で、20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
盤面を各駒の持ち主から見た向きにそろえ、王将と玉将は1つの駒種にまとめた。
各駒種の分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
参照先には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間を参照先とした3区間、21駒種の計63通りの平均も別に求めた。

候補と基準について、参照先との距離を同じ200ペアで比べた。
乱数のシードを1とし、同じ開始手順の2局を1ペアとして、200ペアを復元抽出する操作を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| $M$ | 0.3826 | 0.2776 | +0.1050 | +0.0997〜+0.1096 |
| 人間との距離 | 0.3645 | 0.2980 | +0.0665 | +0.0606〜+0.0728 |

互いの着手が配置に影響するため、この差はこの対戦相手と探索局面数の上限での値である。

### 飛車、角行、麒麟の働き

以前の調査で飛車と角行の進路、麒麟の働きに違いがあったため、[駒の進路と攻守の調査](direct-screlu-piece-mobility.md)に合わせて全400局を調べた。

開始手順を含む21〜100手目のうち、同じ未成の駒に移動先がない状態が自分の20手番以上続いた局を数えた。
移動先には、駒の動きに従って到達できる空き升と敵駒のある升を含め、味方の駒がある升を除いた。
それとは別に、同じ期間に次の3条件がどれも成り立たない状態が、同じ未成の駒で自分の20手番以上続いた局も数えた。
調べたのは「敵の利きのない升に移れる」「敵駒に利いている」「敵の狙う味方の駒を守っている」の3条件である。
飛車と角行はそれぞれ2枚のうち少なくとも1枚が該当すれば1局とした。
また、初期配置の各駒が成った後も追跡し、160手目と終局のうち早い方までに一度でも動いたか、敵駒を取ったか、動く前に取られたかを、枚数で示した。

| 役割 | 駒種 | 移動先なし（局） | 3条件とも欠けた（局） |
|---|---|---:|---:|
| 候補 | 飛車 | 188 | 103 |
| 候補 | 角行 | 212 | 159 |
| 候補 | 麒麟 | 0 | 0 |
| 基準 | 飛車 | 29 | 27 |
| 基準 | 角行 | 58 | 56 |
| 基準 | 麒麟 | 33 | 30 |

次の表では全400局の初期配置の駒をそれぞれ1枚ずつ追い、局数から枚数に単位を変えた。

| 役割 | 駒種 | 初期の枚数 | 動いた（枚） | 敵駒を取った（枚） | 動く前に取られた（枚） |
|---|---|---:|---:|---:|---:|
| 候補 | 飛車 | 800 | 632 | 315 | 67 |
| 候補 | 角行 | 800 | 542 | 220 | 44 |
| 候補 | 麒麟 | 400 | 397 | 126 | 1 |
| 基準 | 飛車 | 800 | 669 | 257 | 14 |
| 基準 | 角行 | 800 | 716 | 463 | 24 |
| 基準 | 麒麟 | 400 | 368 | 121 | 1 |

飛車か角行の少なくとも一方で3条件とも欠けた局は、全400局のうち候補が190局（47.50%）、基準が67局（16.75%）だった。
両方の駒種が該当する局も1局と数えた。
この指標は駒交換の損得や進路を開けるために必要な手数を考慮していない。

### 探索の上限を2万から8万に増やした場合

[1手2万ノードの対局](direct-screlu-combined-vs-v350-nodes20000.md)と今回の対局で共通の有効ペアは200組だった。
これらの200ペアで、候補の得点率は2万ノードで0.6150、8万ノードで0.7150だった。
開始手順をそろえたペアごとの得点率の差を平均すると、8万ノードのほうが10.00パーセントポイント高かった。
差の近似95%信頼区間は+4.45〜+15.55パーセントポイントである。
2万ノードの対局は1局ずつ、8万ノードの対局は同時に最大4局を進めた。どちらにも持ち時間の制限はない。

## 結論

両者の探索の上限を1手8万ノードにそろえると、候補は公開版に対して+159.8 Eloの差をつけた。
同じ200ペアで候補の得点率は2万ノードの0.6150から8万ノードの0.7150に上がった。
8万ノードと持ち時間制の得点率の差は−0.0400で、近似95%信頼区間は0を含んだ。
探索の深さや局面ごとの探索量も変わるので、持ち時間制との得点率の差に処理速度がどれだけ寄与したかは分からない。

角行と飛車では、進路のふさがりと駒を取る機会との関係が異なる。
160手目までに敵駒を取った角行は、候補が800枚中220枚、公開版が800枚中463枚だった。
[2万ノードでの集計](direct-screlu-combined-vs-v350-nodes20000.md#飛車角行麒麟の働き)と同様、飛車は候補のほうが移動先を失った局が多かったが、敵駒を取った枚数も候補のほうが多く、315枚対257枚だった。
