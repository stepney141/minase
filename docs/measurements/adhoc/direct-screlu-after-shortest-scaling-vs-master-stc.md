# direct-screlu-after-shortest-scaling-vs-master-stc

## 目的

未成の龍馬の補正量を全升で一定にした重みと、v2.6.0の探索係数83項目を組み合わせた版を候補とした。
基準には、2026年12月16日に[詰み探索の変更](../../plans/archived/mate-search-shortest-scaling.md)を取り込んだ直後の`master`で第3世代の重みと既定の探索係数を使った。
持ち時間を10秒、1手ごとの加算を0.1秒にして、両者の棋力と駒の働きを比べた。
対局数は途中の結果にかかわらず200ペアとし、重みを選ぶ対局とは別の開始手順を使った。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定したコミットからエンジンをビルドする。

各コミットと`data/matches`を参照できる主作業ツリーのルートから実行する。
集計用のスクリプトは、下記の`src`で指定した作業ツリーから読み込む。
`time`の2つの数値は、持ち時間と1手ごとの加算をミリ秒で表す。
コマンド例の`EvalFile`は、手元の重みファイルの絶対パスに置き換える。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-after-shortest-scaling-vs-master-stc
test ! -e data/matches/direct-screlu-after-shortest-scaling-vs-master-stc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-after-shortest-scaling-vs-master-stc --seed 6813190000000 \
  --candidate commit:5365730e42eac37b27ed04b2e4d7703bc9937237 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/horse/546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7.bin" \
  --baseline commit:7ca23a134ade00d62228f18135d23eb1f68e61b9 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/networks/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-after-shortest-scaling-vs-master-stc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-after-shortest-scaling-vs-master-stc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置を集計する`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)の第1引数には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)のパスを指定した。
[`clockrecompute.py`](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)で思考時間と残り時間を検算し、探索の深さと停止理由を集計した。
どちらのスクリプトにも、最後の2つの引数として測定名と4,096手での打ち切りを含む総ペア数を渡す。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-after-shortest-scaling-vs-master-stc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-after-shortest-scaling-vs-master-stc 200
```

[飛車、角行、麒麟の働き](direct-screlu-piece-selection/activity.py)の集計には、[進路と利きの調査](direct-screlu-piece-mobility.md#コマンドライン)で用意した`api`と`mob`を使った。
`api`は上記の`placement_distance.py`のパス、`mob`はその調査で`mobility`をビルドした作業ディレクトリである。

```bash
compute env OPENBLAS_NUM_THREADS=1 python3 -I "$src/direct-screlu-piece-selection/activity.py" "$api" "$src/direct-screlu-piece-mobility" "$mob/target/release/mobility" direct-screlu-after-shortest-scaling-vs-master-stc 200
```

## エンジン

両者とも[詰み探索のメモリ使用量を減らした変更](direct-screlu-shortest-scaling.md)を含む。
候補では、探索係数83項目に[v2.6.0の値](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を使った。
候補には[龍馬の補正量を一定にした重み](direct-screlu-mean-horse-vs-corrected-gate-ltc.md)を、基準には[第3世代の重み](../nnue-generation-iteration/nnue-generation-iteration-gen3-master-stc.md)を使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `5365730e42eac37b27ed04b2e4d7703bc9937237` | `1b4ab5e370b743a4591418898699f0b76b54aec636ce24f6434e423b854d074d` | `546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7` |
| 基準 | `7ca23a134ade00d62228f18135d23eb1f68e61b9` | `826a0a8ce88c05f4030fef0df6279b892a3eeec2a2b71c02a8502d0c8f3c40d5` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表（`USI_Hash`）を256 MiBとし、投了と相手の手番での先読みを無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
開始手順の生成に使う乱数の基本シードを`6813190000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
どちらかの局が4,096手で打ち切られた場合は、そのペアを破棄し、両局とも勝敗の集計から除いた。

これと並行して、17番と18番のコアで1手に読む局面数を固定した別の対局を行い、19番のコアで検算や表示の確認を行った。
メモリ不足で処理が停滞しなかったかを調べるため、各ペアを保存した時点で停滞率（`/proc/pressure/memory`の`some avg10`）を記録したところ、200回とも0.00%だった。
同時に記録した利用可能メモリの推定値（Linuxの`MemAvailable`）は、200回の観測で最小11.28 GiBだった。

## 結果

候補の得点率は79.25%だった。
各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
候補の合計得点が0、0.5、1、1.5、2点だったペアをそれぞれ数え、この順の度数分布をペンタノミアル度数（pentanomial）とした。
ペアを単位に求めた得点率の95%信頼区間を[レーティング差に換算した](../../guides/sprt.md#統計的手続き)。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
対局の経過時間は、対局実行器が計測した実行時間（`active_wall_time_ns`）を秒に換算した値である。
複数の対局を同時に進めているため、両者の思考時間の総和とは異なる。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 316勝82敗2分、0.7925 |
| ペンタノミアル度数 | `[4, 0, 74, 2, 120]` |
| 基準に対する候補のレーティング差と95%信頼区間 | +232.8 Elo（+196.3〜+274.5 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,711.8秒 |

候補は先手でも後手でも勝ち越した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 153 | 46 | 1 | 0.7675 |
| 後手 | 163 | 36 | 1 | 0.8175 |

### 思考時間と探索の深さ

思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
探索の深さは、反復深化探索で最後に完了した反復の深さを手数で表したものである。
深さ1の反復も終わらなかった手は平均の計算から除いた。
探索の停止理由のうち、時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。表にはそれぞれの着手数を示す。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 400 | 13,071.326 | 421.774 | 1.054 |
| 基準 | 400 | 13,204.722 | 276.678 | 0.692 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 94,931 | 0 | 16.80 | 137.69 | 830 | 94,101 |
| 基準 | 94,814 | 0 | 14.92 | 139.27 | 1,453 | 93,361 |

### 駒の配置

対局の序中盤で、候補と基準の駒の配置がそれぞれ人間の上位者や他のエンジンとどれだけ異なるかを調べた。
[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含めて初期局面から数えた20〜59手、60〜99手、100〜159手の3区間を使った。
20手目から4手ごとに未成の駒の位置を記録したため、各区間の最後の観測は順に56手目、96手目、156手目である。
駒の持ち主から見た升を使い、王将と玉将は1つの駒種にまとめた。
区間と駒種ごとに分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
[駒配置の参照分布](piece-placement-census.md)には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間の上位者の棋譜を参照した63通りに限った平均も求めた。

候補と基準について、参照先との距離を同じ200ペアで比べた。
差の区間はブートストラップ法で求めた。
乱数のシードを1とし、開始手順のペアを単位に復元抽出を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
差が正なら、候補の駒配置の方が参照先から遠い。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| 全189通りの平均距離 $M$ | 0.3830 | 0.2775 | +0.1055 | +0.1001〜+0.1098 |
| 人間の上位者との距離 | 0.3668 | 0.2992 | +0.0676 | +0.0618〜+0.0738 |

差は丸める前の値から求めた。
互いの着手が配置に影響するため、対戦相手や持ち時間が変わると同じ差になるとは限らない。

### 飛車、角行、麒麟の働き

[序中盤の調査](direct-screlu-piece-mobility.md)で見られた飛車と角行の働きの乏しさや、麒麟が8筋の最下段にとどまる傾向が今回も現れるか、全400局を調べた。
21〜100手目に、同じ飛車か角行について、敵の利きがない升に動けず、敵駒に利かず、敵に狙われた味方の駒も守れない状態が自分の20手番以上続いた局を数えた。
駒取りの列は、成った後も含め、160手目までに一度でも敵駒を取った枚数を初期の総枚数で割った値である。
最後の列では、20〜96手目の4手ごとに未成の麒麟を観測し、持ち主から見て8筋の最下段にいた回数を全観測回数で割った。

| 役割 | 飛車か角行が3条件とも欠いた局 | 飛車で駒取り | 角行で駒取り | 麒麟で駒取り | 麒麟が8筋の最下段 |
|---|---:|---:|---:|---:|---:|
| 候補 | 166/400（41.5%） | 311/800（38.9%） | 201/800（25.1%） | 108/400（27.0%） | 1,970/7,654（25.7%） |
| 基準 | 84/400（21.0%） | 243/800（30.4%） | 423/800（52.9%） | 126/400（31.5%） | 20/7,624（0.3%） |

## 結論

候補の得点率は79.25%だった。飛車か角行が3条件とも欠いた局の割合は、基準の21.0%に対して候補では41.5%だった。
角行で駒を取った割合も基準の52.9%に対し候補では25.1%で、27.8ポイント低かった。
この比較では評価関数と探索係数を同時に替えたため、飛車や角行の働きが勝敗にどれだけ影響したかは切り分けられない。
