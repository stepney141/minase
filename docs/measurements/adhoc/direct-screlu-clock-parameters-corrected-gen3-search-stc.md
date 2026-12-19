# 旧系列で序中盤の駒位置表を補正した重みを使い、探索係数83項目を第3世代用にそろえて時間配分を比較する

## 目的

旧系列で序中盤の駒位置表を補正した重みを使い、時間配分の係数17項目にv2.6.0の値を使う候補と、第3世代用の値を使う基準を短時間対局で比べる。
残る探索係数83項目は両者とも第3世代用の値にそろえた。
全200ペアを指し終えた時点の得点率を調べるための測定で、係数の採否は決めない。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
[係数を指定できる実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を`tuner`という名前で用意し、`data/matches`を置いたリポジトリのルートから実行する。
以下は測定時のファイル配置であり、対局実行器、`tuner`、重みを指定する`EvalFile`、および集計に使うスクリプトのパスは実行環境に合わせる。
`compute`は作業機でメモリ使用量を制限する。コマンドの`CARGO_BUILD_JOBS`と`CARGO_NET_OFFLINE`はビルドの設定で、対局の並列数は`--concurrency`で指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-clock-parameters-corrected-gen3-search-stc
test ! -e data/matches/direct-screlu-clock-parameters-corrected-gen3-search-stc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-clock-parameters-corrected-gen3-search-stc --seed 6813800000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --candidate-option Tune_ExpectedPlies=436 \
  --candidate-option Tune_MinMoves=42 \
  --candidate-option Tune_IncrementShare=99 \
  --candidate-option Tune_HardSoftRatio=755 \
  --candidate-option Tune_HardRemainingShare=50 \
  --candidate-option Tune_IterationRatio=152 \
  --candidate-option Tune_TimeFallingBase=33 \
  --candidate-option Tune_TimeFallingPrevious=2141 \
  --candidate-option Tune_TimeFallingIteration=1351 \
  --candidate-option Tune_TimeReductionIntercept=462 \
  --candidate-option Tune_TimeReductionSlope=84 \
  --candidate-option Tune_TimeReductionScale=2651 \
  --candidate-option Tune_TimeInstabilityBase=1255 \
  --candidate-option Tune_TimeInstabilitySlope=803 \
  --candidate-option Tune_TimeEffortIntercept=1752 \
  --candidate-option Tune_TimeEffortSlope=-788 \
  --candidate-option Tune_TimeAdvantage=897 \
  --baseline "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-clock-parameters-corrected-gen3-search-stc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-clock-parameters-corrected-gen3-search-stc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置を集計する`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)の第1引数には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)のパスを指定した。
[思考時間と残り時間を検算する`clockrecompute.py`](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)で探索の深さと停止理由を集計した。
どちらのスクリプトにも、最後の2つの引数として測定名と打ち切った対局を含む総ペア数を渡す。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-clock-parameters-corrected-gen3-search-stc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-clock-parameters-corrected-gen3-search-stc 200
```

## エンジン

両者とも旧系列の序中盤の駒位置表を補正した評価関数を使い、通常の探索係数83項目を第3世代用の値にそろえた。
[旧系列](../time-instability-scaling/time-instability-scaling.md)と[第3世代](nnue-gen3-search-retune.md)の係数は、それぞれの重みを固定し、同時摂動確率近似法で調整した。今回は思考時間の配分に関わる17項目だけを替えた。両者には、`tuning`機能を有効にした同一の実行ファイルと同一の重みを使った。
時間配分の17項目は、候補にだけv2.6.0の値を指定した。基準では指定を省き、第3世代用の既定値を使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表（`USI_Hash`）を256 MiBとし、投了と相手の手番での先読みを無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
開始手順の生成に使う乱数の基本シードを`6813800000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
全200ペアの400局のうち、片方でも4,096手で打ち切ったペアは、両局とも勝敗の集計から除いた。

測定中は、対局に割り当てたCPUとは別のCPU 17〜19で、ほかの対局記録の集計や再現手順の確認を進めた。持ち時間付きの対局はこの測定に限った。
各ペアを保存したときのメモリ不足による処理の停滞率（`/proc/pressure/memory`の`some avg10`）は200回とも0.00%だった。
利用可能なメモリの推定値（Linuxの`MemAvailable`）は、ペアごとに記録した200回の観測で最小8.75 GiBだった。

## 結果

集計を検算するため、保存した各対局の勝敗を`fixed.py`で数え直した。ペアの得点分布は`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
[対局の手引き](../../guides/sprt.md#統計的手続き)に従い、ペアを単位に求めた得点率の95%信頼区間をレーティング差に換算した。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。

対局の経過時間は、対局実行器が計測した実行時間（`active_wall_time_ns`）を秒に換算した値である。
複数の対局を同時に進めているため、全局で両者が使った思考時間の総和とは異なる。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効197、破棄3 |
| 候補の勝敗と得点率 | 207勝165敗22分、0.5533 |
| ペンタノミアル度数 | `[33, 9, 93, 7, 55]` |
| レーティング差と95%信頼区間 | +37.2 Elo（+4.3〜+70.7 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,992.2秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 105 | 79 | 13 | 0.5660 |
| 後手 | 102 | 86 | 9 | 0.5406 |

除いた3ペア6局のうち、打ち切った3局だけに勝敗を仮定し、残る3局には実際の結果を使った。
打ち切りをすべて候補の負けとすると、全200ペアでの得点率は0.5463、すべて候補の勝ちとすると0.5538となる。
これは打ち切りの影響を示す範囲であり、信頼区間ではない。

### 思考時間と探索の深さ

思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
探索の深さは、反復深化探索で最後に完了した反復の深さを手数で表したものである。
深さ1の反復も終わらなかった手は平均の計算から除いた。
時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。

#### 有効ペアの時間と深さ

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 394 | 12,586.370 | 910.630 | 2.311 |
| 基準 | 394 | 12,916.226 | 578.574 | 1.468 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 95,570 | 0 | 16.45 | 131.70 | 411 | 95,159 |
| 基準 | 95,548 | 0 | 16.26 | 135.18 | 384 | 95,164 |

#### 破棄ペアの時間と深さ

この表では両者とも深さの上限に達した着手が0件だったため、`depth`の列を省いた。

手数の上限まで続いた局を含むため、有効ペアとは別に集計した。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 6 | 692.009 | 26.091 | 4.349 |
| 基準 | 6 | 688.554 | 29.646 | 4.941 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 6,581 | 0 | 32.20 | 105.15 | 14 | 6,567 |
| 基準 | 6,582 | 0 | 32.01 | 104.61 | 14 | 6,568 |

### 駒の配置

時間配分だけを替えたときに序中盤の駒組みにも差が出るかを調べるため、人間の上位者や他のエンジンを参照して駒の配置を比較した。
[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含めて初期局面から数えた20〜59手、60〜99手、100〜159手の3区間を使った。
この範囲で4の倍数となる手数ごとに、20手目から156手目まで成っていない駒の位置を記録した。
駒の持ち主から見た升を使い、王将と玉将は1つの駒種にまとめた。
区間と駒種ごとに分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
[駒配置の参照分布](piece-placement-census.md)には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
参照先を人間の上位者だけに絞った場合も、3区間と21駒種を組み合わせた63通りの平均を求めた。

手数上限に達した局でも序中盤の配置は分かるため、駒配置の比較には全200ペアを使った。
差の95%区間はブートストラップ法で求めた。乱数のシードを1とし、200ペアからの復元抽出を1,000回繰り返した。
2つの平均距離それぞれについて、各回で候補の値から基準の値を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
差が正なら、候補の駒配置の方が参照先から遠い。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| 全189通りの平均距離 $M$ | 0.4752 | 0.4745 | +0.0007 | −0.0025〜+0.0040 |
| 人間の上位者との平均距離（63通り） | 0.4531 | 0.4529 | +0.0002 | −0.0034〜+0.0038 |

差は丸める前の値から求めた。

駒の配置は対局者双方の着手で変わるため、対戦相手や持ち時間が変わると同じ差になるとは限らない。

## 結論

時間配分をv2.6.0に替えた候補の得点率は、有効197ペアで0.5533（55.33%）だった。推定差は+37.2 Eloで、95%信頼区間は+4.3〜+70.7 Eloだった。
打ち切った3局をすべて候補の負けとしても得点率は50%を上回る。

候補は基準より1手あたりの平均思考時間が3.48ミリ秒短く、平均で0.19手深く読んだ。駒配置の2つの平均距離については、いずれも差の95%区間に0が含まれた。
