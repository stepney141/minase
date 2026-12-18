# v2.6.0の重みで探索係数83項目を第3世代用に替えたときの棋力

## 目的

v2.6.0の探索係数は、調整に用いた重みで第3世代の係数に勝ち越すかを調べた。
両者の評価関数には探索係数の調整に用いた[v2.6.0の重み](direct-screlu-tuning-transfer.md)を使った。
この重みをVと呼ぶ。
[探索係数の4群](direct-screlu-groups-in-play.md)すべてにv2.6.0用の値を使う側をV15、第3世代用の値を使う側をV0と表す。
基準のV15ではv2.6.0用の探索係数を使った。
候補のV0では、[4群の探索係数83項目](direct-screlu-parameter-groups.md)をすべて第3世代用に替えた。
時間配分の係数は替えず、探索の上限を1手2万ノードにそろえた。

## コマンドライン

上記のリンク先に従って重みを用意し、主作業ツリーのルートから実行する。
対局記録の出力先には未作成のディレクトリを指定する。
対局と集計にはminase 3.4.0の対局実行器を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。

対局する両者には[係数を切り替えられる実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を使う。
ビルドした`minase`を次のコマンドにある`tuner`のパスに置く。
`tuner`の既定値は第3世代用なので、v2.6.0の値を使う基準にだけ、値が異なる83項目を`Tune_`で始まるオプションで指定する。
`EvalFile`には「エンジン」節の表に示したSHA-256と一致する重みを指定する。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
最初の`jq`コマンドで`summary.json`の経過時間を秒に換算する。
次のコマンドで破棄したペア（`category`が`null`）を除き、候補の勝ち、負け、引き分けを数える。
保存済みの記録からこの2つを集計する場合は`dir=`の行から実行する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-switch-all-on-v260-nodes20000
compute taskset -c 17-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-switch-all-on-v260-nodes20000 --seed 6813360000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin" \
  --baseline "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin" \
  --baseline-option Tune_LmrDivisor=201 \
  --baseline-option Tune_LmrHistoryThreshold=631 \
  --baseline-option Tune_LmrHistoryScale=109 \
  --baseline-option Tune_LmrMaxReduction=7 \
  --baseline-option Tune_LmrBase=17 \
  --baseline-option Tune_LmrOffset=196 \
  --baseline-option Tune_LmrNonImproving=3 \
  --baseline-option Tune_LmrPvReduction=132 \
  --baseline-option Tune_LmrTtPv=42 \
  --baseline-option Tune_LmrTtPvBase=5 \
  --baseline-option Tune_LmrTtPvPv=31 \
  --baseline-option Tune_LmrTtPvValue=97 \
  --baseline-option Tune_LmrTtPvDepth=35 \
  --baseline-option Tune_LmrTtPvDepthCutNode=193 \
  --baseline-option Tune_LmrCorrection=40 \
  --baseline-option Tune_LmrCutNode=361 \
  --baseline-option Tune_LmrCutNodeNoTtMove=190 \
  --baseline-option Tune_LmrTtCapture=1 \
  --baseline-option Tune_LmrCutoffCount=51 \
  --baseline-option Tune_LmrCutoffCountMany=228 \
  --baseline-option Tune_LmrCutoffCountAllNode=196 \
  --baseline-option Tune_LmrTtMove=474 \
  --baseline-option Tune_LmrAlphaEval=1 \
  --baseline-option Tune_LmrNoTtMove=122 \
  --baseline-option Tune_LmrAllNode=125 \
  --baseline-option Tune_LmrDeeperMargin=96 \
  --baseline-option Tune_LmrShallowerMargin=34 \
  --baseline-option Tune_ContinuationPruning=3056 \
  --baseline-option Tune_FutilityBase=60 \
  --baseline-option Tune_FutilityLmrDepth=91 \
  --baseline-option Tune_FutilityAboveAlpha=116 \
  --baseline-option Tune_QuietSeeMargin=40 \
  --baseline-option Tune_LmpBase=3806 \
  --baseline-option Tune_LmpSlope=20 \
  --baseline-option Tune_LmpNonImproving=26 \
  --baseline-option Tune_ReverseFutilityMultBase=181 \
  --baseline-option Tune_ReverseFutilityMultSlope=8 \
  --baseline-option Tune_ReverseFutilityNoTtHit=4 \
  --baseline-option Tune_ReverseFutilityImproving=9 \
  --baseline-option Tune_ReverseFutilityOpponentWorsening=1 \
  --baseline-option Tune_ReverseFutilityCorrection=195 \
  --baseline-option Tune_RazoringDepthMargin=1313 \
  --baseline-option Tune_SeeDepthMargin=301 \
  --baseline-option Tune_SeeCaptureHistory=160 \
  --baseline-option Tune_CaptureFutilityBase=356 \
  --baseline-option Tune_CaptureFutilityLmrDepth=386 \
  --baseline-option Tune_CaptureFutilityHistory=381 \
  --baseline-option Tune_AspirationDelta=95 \
  --baseline-option Tune_AspirationScoreWidth=5 \
  --baseline-option Tune_AspirationGrowth=156 \
  --baseline-option Tune_NullMoveBase=9839 \
  --baseline-option Tune_NullMoveSlope=556 \
  --baseline-option Tune_NullMoveEvalScale=283 \
  --baseline-option Tune_NullMoveEvalMargin=-50 \
  --baseline-option Tune_NullMoveEvalDepth=45 \
  --baseline-option Tune_NullMoveEvalImproving=335 \
  --baseline-option Tune_NullMoveFailHighBonus=62 \
  --baseline-option Tune_HistoryBonusSlope=376 \
  --baseline-option Tune_HistoryBonusBase=-43 \
  --baseline-option Tune_HistoryBonusCap=2009 \
  --baseline-option Tune_HistoryMalusSlope=692 \
  --baseline-option Tune_HistoryMalusBase=-198 \
  --baseline-option Tune_HistoryMalusCap=1938 \
  --baseline-option Tune_HistoryMalusDecay=1024 \
  --baseline-option Tune_HistoryTtCutoffBonus=144 \
  --baseline-option Tune_HistoryTtMoveBonus=250 \
  --baseline-option Tune_HistoryPriorBonus=523 \
  --baseline-option Tune_HistoryEvalDiff=1 \
  --baseline-option Tune_HistoryDecay=6 \
  --baseline-option Tune_CaptureHistoryDecay=79 \
  --baseline-option Tune_CaptureHistoryScale=1404 \
  --baseline-option Tune_OrderingCheckBonus=14024 \
  --baseline-option Tune_OrderingThreatWeight=3367 \
  --baseline-option Tune_CorrectionPawnWeight=36 \
  --baseline-option Tune_CorrectionMinorWeight=160 \
  --baseline-option Tune_CorrectionNonPawnWeight=99 \
  --baseline-option Tune_CorrectionContinuationWeight=200 \
  --baseline-option Tune_CorrectionContinuation6Weight=189 \
  --baseline-option Tune_CorrectionBonus=53 \
  --baseline-option Tune_CorrectionFailLowBonus=65 \
  --baseline-option Tune_DeltaMargin=78 \
  --baseline-option Tune_QsearchSeeMargin=83 \
  --baseline-option Tune_QsearchMoveLimit=8 \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 2 \
  elo --pairs 200
dir=data/matches/direct-screlu-switch-all-on-v260-nodes20000
jq -er '.active_wall_time_ns / 1000000000' "$dir/summary.json"
compute jq -r '
  select(.category != null) | .games[] |
  if .termination.kind == "adjudicated_draw" then "draw"
  elif .termination.kind != "adjudicated_win" then error("unexpected termination")
  elif .termination.winner == .candidate_color then "win"
  else "loss" end
' "$dir"/pairs/*.json | sort | uniq -c
```

## エンジン

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`で`tuning`機能を有効にしてビルドした。
両者に同じ実行ファイルと重みを使った。

| ファイル | SHA-256 |
|---|---|
| 実行ファイル | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` |
| v2.6.0の重み | `2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には17〜18番のコアを使い、同時に最大2局を進めた。
ほかの測定と並行したため、結果の表に記した経過時間は探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813360000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局が4,096手で打ち切りになったペアは、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら、候補が基準に勝ち越したことを示す。
ペンタノミアル度数は、2局での候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効196（392局）、破棄4 |
| 候補の成績 | 177勝198敗17分、得点率47.32% |
| ペンタノミアル度数 | `[49, 8, 93, 7, 39]` |
| 棋力差と95%信頼区間 | −18.6 Elo（−52.2〜+14.6 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した対局の時間は重複して数えない） | 2,685.4秒 |

2手番で、2万ノードを使い切る前に探索が上限の深さ256に達した。
上限に達した手番でも指し手は返された。
第63ペアは集計に含めたが、第78ペアはもう一方の対局が手数の上限に達したため除いた。
次の表のペア番号は1から始まり、「局」はペア内の対局順を示す。
手数には開始手順を含めた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ256 | 63 | 2 | 基準 | 759手目 `12j12k` |
| 深さ256 | 78 | 2 | 候補 | 624手目 `8k8l` |

破棄した4ペアでは4局を4,096手で打ち切り、残る4局は候補の1勝3敗0分だった。
破棄したペアも含め、打ち切った4局をすべて候補の負けとしたときの全400局の得点率は46.63%、すべて勝ちとしたときは47.63%だった。

## 結論

基準のV15に対するV0の棋力差は−18.6 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
