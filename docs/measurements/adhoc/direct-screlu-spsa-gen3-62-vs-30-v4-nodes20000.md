# 第3世代の重みで探索係数62項目を旧版の値に戻した対局（G62 対 J）

## 目的

探索係数の調整で使う対局を半分に絞ったとき、調整結果がどれだけ変わるかを手がかりに、係数を2群に分けて対局成績を調べた。
候補G62には[第3世代](direct-screlu-generation-matches.md)の重みを使い、第3世代用の探索係数のうち62項目を旧版v2.6.0の値に戻した。

第3世代の重みで[同時摂動確率近似法（SPSA）による調整](nnue-gen3-search-retune.md)を行ったときは、1回の更新で8通りの開始手順から先後を入れ替えて2局ずつ指した。
[更新の再計算](direct-screlu-spsa-halves.md)では、8ペアから4ペアを選び、得点差を2倍した。4ペアの選び方は70通りで、それぞれ3,750回の更新を通じて同じ順番の4ペアを使った。
調整で整数値が変わった探索係数83項目のうち、21項目はどの選び方でも開始値から元の調整と同じ方向に動いた。
残る62項目は、少なくとも1通りで最終値が開始値と一致するか、元の調整とは逆向きに動いた。
この対局でv2.6.0の値に戻したのは後者である。ほかの探索係数と時間配分の係数は第3世代用のままとした。

基準のJは、旧型と同じ教師ファイル30本を第3世代の構造と[標準レシピv4](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)で学んだ重みと、第3世代用の探索係数を組み合わせた。
探索速度の影響を抑えるため、両者とも1手に読む局面数の上限を2万ノードにそろえた。

## コマンドライン

対局記録と重みを置いた主作業ツリーのルートから実行する。
[係数を指定できる実行ファイルのビルド手順](direct-screlu-depth-by-search-parameters.md#コマンドライン)に従い、生成した `$out/release/minase` を `tuner` という名前で `data/strength-20261213/resume-20261214/parameter-play/` に置く。
これを候補として使い、旧版の値に戻す62項目を `--candidate-option Tune_…` で指定する。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器が `--baseline` で指定したコミットから、基準のエンジンをオフラインでビルドする。ビルドは最大4並列とする。

結果の節に示すペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
コマンド中の2つの `EvalFile` には、エンジンの節に示した重みを指定している。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-spsa-gen3-62-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-spsa-gen3-62-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --candidate-option Tune_LmrDivisor=201 \
  --candidate-option Tune_LmrHistoryThreshold=631 \
  --candidate-option Tune_LmrHistoryScale=109 \
  --candidate-option Tune_LmrMaxReduction=7 \
  --candidate-option Tune_LmrBase=17 \
  --candidate-option Tune_LmrOffset=196 \
  --candidate-option Tune_LmrNonImproving=3 \
  --candidate-option Tune_LmrPvReduction=132 \
  --candidate-option Tune_LmrTtPv=42 \
  --candidate-option Tune_LmrTtPvPv=31 \
  --candidate-option Tune_LmrTtPvDepth=35 \
  --candidate-option Tune_LmrTtPvDepthCutNode=193 \
  --candidate-option Tune_LmrCorrection=40 \
  --candidate-option Tune_LmrCutNode=361 \
  --candidate-option Tune_LmrCutNodeNoTtMove=190 \
  --candidate-option Tune_LmrCutoffCountMany=228 \
  --candidate-option Tune_LmrCutoffCountAllNode=196 \
  --candidate-option Tune_LmrNoTtMove=122 \
  --candidate-option Tune_LmrAllNode=125 \
  --candidate-option Tune_LmrDeeperMargin=96 \
  --candidate-option Tune_LmrShallowerMargin=34 \
  --candidate-option Tune_ContinuationPruning=3056 \
  --candidate-option Tune_FutilityBase=60 \
  --candidate-option Tune_FutilityLmrDepth=91 \
  --candidate-option Tune_FutilityAboveAlpha=116 \
  --candidate-option Tune_QuietSeeMargin=40 \
  --candidate-option Tune_LmpBase=3806 \
  --candidate-option Tune_LmpNonImproving=26 \
  --candidate-option Tune_ReverseFutilityNoTtHit=4 \
  --candidate-option Tune_ReverseFutilityImproving=9 \
  --candidate-option Tune_ReverseFutilityOpponentWorsening=1 \
  --candidate-option Tune_ReverseFutilityCorrection=195 \
  --candidate-option Tune_RazoringDepthMargin=1313 \
  --candidate-option Tune_SeeDepthMargin=301 \
  --candidate-option Tune_SeeCaptureHistory=160 \
  --candidate-option Tune_CaptureFutilityLmrDepth=386 \
  --candidate-option Tune_CaptureFutilityHistory=381 \
  --candidate-option Tune_AspirationDelta=95 \
  --candidate-option Tune_AspirationScoreWidth=5 \
  --candidate-option Tune_AspirationGrowth=156 \
  --candidate-option Tune_NullMoveBase=9839 \
  --candidate-option Tune_NullMoveEvalScale=283 \
  --candidate-option Tune_NullMoveEvalMargin=-50 \
  --candidate-option Tune_NullMoveEvalImproving=335 \
  --candidate-option Tune_HistoryBonusSlope=376 \
  --candidate-option Tune_HistoryBonusBase=-43 \
  --candidate-option Tune_HistoryMalusSlope=692 \
  --candidate-option Tune_HistoryMalusBase=-198 \
  --candidate-option Tune_HistoryMalusCap=1938 \
  --candidate-option Tune_HistoryMalusDecay=1024 \
  --candidate-option Tune_HistoryTtMoveBonus=250 \
  --candidate-option Tune_HistoryPriorBonus=523 \
  --candidate-option Tune_HistoryEvalDiff=1 \
  --candidate-option Tune_HistoryDecay=6 \
  --candidate-option Tune_CaptureHistoryDecay=79 \
  --candidate-option Tune_OrderingCheckBonus=14024 \
  --candidate-option Tune_OrderingThreatWeight=3367 \
  --candidate-option Tune_CorrectionPawnWeight=36 \
  --candidate-option Tune_CorrectionBonus=53 \
  --candidate-option Tune_CorrectionFailLowBonus=65 \
  --candidate-option Tune_DeltaMargin=78 \
  --candidate-option Tune_QsearchMoveLimit=8 \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/direct-screlu-spsa-gen3-62-vs-30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補も同じコミットからビルドした。候補では係数を指定できるように`tuning`機能を有効にした。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数と対局者の記号 | 重みのSHA-256 |
|---|---|---|
| 候補 | 教師ファイル129本で学んだ第3世代の評価関数（G62） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
経過時間は、対局実行器が対局を開始してから終了するまでにかかった時間である。ほかの測定も並行していたので、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813220000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
1局でも4,096手で勝敗が決まらなければ、そのペアの2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位とし、[統計的手続き](../../guides/sprt.md#統計的手続き)に従って得点率とその95%信頼区間を棋力差に換算した。
異常件数には対局実行器の全項目を示した。拒否着手とは、審判が合法と判定した相手の着手をエンジンが受け付けなかった反則である。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 175勝224敗1分、得点率43.88% |
| ペンタノミアル度数 | `[54, 0, 116, 1, 29]` |
| 棋力差と95%信頼区間 | −42.8 Elo（−74.2〜−12.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 880.0秒 |

第126ペア第1局で候補が指した995手目の `9i5e` では、2万ノードを使い切る前に探索の深さが上限の256手に達した。
手数は開始手順を含めて数えた。その後も対局を続け、この局を勝敗の集計に含めた。

## 結論

基準のJに対するG62の棋力差は−42.8 Eloと推定された。
95%信頼区間の上限は0を下回り、この条件ではG62がJに負け越した。
