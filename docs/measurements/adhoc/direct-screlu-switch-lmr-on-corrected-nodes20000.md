# 補正版の重みで探索順の遅い手を浅く読む処理に使う係数27項目を第3世代用に替えたときの棋力

## 目的

両者の評価関数に[旧系列の駒位置表を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)を使った。
基準のC15にはv2.6.0用の探索係数を使った。候補のC14では、[探索係数の4群](direct-screlu-parameter-groups.md)のうち群1の27項目だけを第3世代用に替えた。
時間配分の係数は共通とし、1手2万ノードで対局した。

記号のCは旧系列の補正版を表す。末尾の数字は、v2.6.0の値を使う群の[番号の和](direct-screlu-groups-in-play.md)である。
群の番号は1、2、4、8なので、全群にv2.6.0の値を使うと15、全群に第3世代用の値を使うと0になる。

## コマンドライン

重みを用意し、主作業ツリーのルートから実行する。対局記録の出力先には未作成のディレクトリを指定する。
対局を進めて結果を集計するのはminase 3.4.0の対局実行器である。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。

対局する両者には[係数を切り替えられる実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を使う。このファイルを次のコマンドにある`tuner`のパスに置く。
`tuner`の既定値は第3世代用なので、`Tune_`で始まるオプションはv2.6.0の値を使う項目だけに指定する。
`EvalFile`には「エンジン」節の表に示したSHA-256と一致する重みを指定する。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
最初の`jq`コマンドで`summary.json`の経過時間を秒に換算する。次のコマンドで`category`が`null`のペアを除き、候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-switch-lmr-on-corrected-nodes20000
compute taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-switch-lmr-on-corrected-nodes20000 --seed 6813360000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --candidate-option Tune_ContinuationPruning=3056 \
  --candidate-option Tune_FutilityBase=60 \
  --candidate-option Tune_FutilityLmrDepth=91 \
  --candidate-option Tune_FutilityAboveAlpha=116 \
  --candidate-option Tune_QuietSeeMargin=40 \
  --candidate-option Tune_LmpBase=3806 \
  --candidate-option Tune_LmpSlope=20 \
  --candidate-option Tune_LmpNonImproving=26 \
  --candidate-option Tune_ReverseFutilityMultBase=181 \
  --candidate-option Tune_ReverseFutilityMultSlope=8 \
  --candidate-option Tune_ReverseFutilityNoTtHit=4 \
  --candidate-option Tune_ReverseFutilityImproving=9 \
  --candidate-option Tune_ReverseFutilityOpponentWorsening=1 \
  --candidate-option Tune_ReverseFutilityCorrection=195 \
  --candidate-option Tune_RazoringDepthMargin=1313 \
  --candidate-option Tune_SeeDepthMargin=301 \
  --candidate-option Tune_SeeCaptureHistory=160 \
  --candidate-option Tune_CaptureFutilityBase=356 \
  --candidate-option Tune_CaptureFutilityLmrDepth=386 \
  --candidate-option Tune_CaptureFutilityHistory=381 \
  --candidate-option Tune_AspirationDelta=95 \
  --candidate-option Tune_AspirationScoreWidth=5 \
  --candidate-option Tune_AspirationGrowth=156 \
  --candidate-option Tune_NullMoveBase=9839 \
  --candidate-option Tune_NullMoveSlope=556 \
  --candidate-option Tune_NullMoveEvalScale=283 \
  --candidate-option Tune_NullMoveEvalMargin=-50 \
  --candidate-option Tune_NullMoveEvalDepth=45 \
  --candidate-option Tune_NullMoveEvalImproving=335 \
  --candidate-option Tune_NullMoveFailHighBonus=62 \
  --candidate-option Tune_HistoryBonusSlope=376 \
  --candidate-option Tune_HistoryBonusBase=-43 \
  --candidate-option Tune_HistoryBonusCap=2009 \
  --candidate-option Tune_HistoryMalusSlope=692 \
  --candidate-option Tune_HistoryMalusBase=-198 \
  --candidate-option Tune_HistoryMalusCap=1938 \
  --candidate-option Tune_HistoryMalusDecay=1024 \
  --candidate-option Tune_HistoryTtCutoffBonus=144 \
  --candidate-option Tune_HistoryTtMoveBonus=250 \
  --candidate-option Tune_HistoryPriorBonus=523 \
  --candidate-option Tune_HistoryEvalDiff=1 \
  --candidate-option Tune_HistoryDecay=6 \
  --candidate-option Tune_CaptureHistoryDecay=79 \
  --candidate-option Tune_CaptureHistoryScale=1404 \
  --candidate-option Tune_OrderingCheckBonus=14024 \
  --candidate-option Tune_OrderingThreatWeight=3367 \
  --candidate-option Tune_CorrectionPawnWeight=36 \
  --candidate-option Tune_CorrectionMinorWeight=160 \
  --candidate-option Tune_CorrectionNonPawnWeight=99 \
  --candidate-option Tune_CorrectionContinuationWeight=200 \
  --candidate-option Tune_CorrectionContinuation6Weight=189 \
  --candidate-option Tune_CorrectionBonus=53 \
  --candidate-option Tune_CorrectionFailLowBonus=65 \
  --candidate-option Tune_DeltaMargin=78 \
  --candidate-option Tune_QsearchSeeMargin=83 \
  --candidate-option Tune_QsearchMoveLimit=8 \
  --baseline "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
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
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/direct-screlu-switch-lmr-on-corrected-nodes20000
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

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`で`tuning`機能を有効にしてビルドした。両者に同じ実行ファイルと重みを使った。

| ファイル | SHA-256 |
|---|---|
| 実行ファイル | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` |
| 補正版の重み | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、結果の表に記した経過時間は探索速度の比較には使わない。

乱数の種を`6813360000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局が4,096手で打ち切りになったペアは、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、2局での候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効197（394局）、破棄3 |
| 候補の成績 | 175勝208敗11分、得点率45.81% |
| ペンタノミアル度数 | `[45, 8, 110, 3, 31]` |
| 棋力差と95%信頼区間 | −29.2 Elo（−60.1〜+1.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は1回だけ計上） | 733.0秒 |

7手番で深さ1の探索を終える前に2万ノードを使い切り、評価値を記録できなかった。
探索が止まった後も対局は続いた。次の表の「局」はペア内の対局順を示す。手数には開始手順を含めた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ1未満 | 165 | 2 | 候補 | 250手目 `8f8g`、252手目 `8g8h`、254手目 `8h8i` |
| 深さ1未満 | 165 | 2 | 基準 | 251手目 `2h2g`、253手目 `11g11f`、255手目 `2g2f` |
| 深さ1未満 | 200 | 1 | 基準 | 218手目 `8e8f` |

破棄した3ペアでは3局を4,096手で打ち切り、残る3局は候補の2勝1敗0分だった。
破棄したペアも含め、打ち切った3局をすべて候補の負けとしたときの全400局の得点率は45.63%、すべて勝ちとしたときは46.38%だった。

## 結論

基準のC15に対するC14の棋力差は−29.2 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
