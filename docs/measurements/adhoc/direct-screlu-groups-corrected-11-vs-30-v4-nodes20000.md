# 旧型の補正版の探索係数を調べるための対局（C11 対 J）

## 目的

評価関数によって探索係数の効果がどう変わるかを調べた。
[探索係数83項目を4群に分けた調査](direct-screlu-groups-on-recorded-positions.md)と同様に、群ごとにv2.6.0の重みで調整した値か、第3世代用の値かを選んだ。
この16通りの組み合わせを、旧型の補正版と第3世代でそれぞれ試した。

共通の相手Jの評価関数には、[旧型の補正版](../../plans/archived/direct-screlu-evaluation.md)と同じ教師ファイル30本から[第3世代と同じ構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)を使った。
Jの探索係数は第3世代向けに調整した値に固定した。

ここでは、旧型の補正版の重みを使うC11とJの対局を報告する。
比較する探索係数83項目のうち、「探索順の遅い手を浅く読む処理」「枝刈りと探索開始局面での処理」「静止探索」の3群に属する計60項目をv2.6.0の値に替え、残る23項目は第3世代用の値のままにした。
時間配分の影響を除くため、両者とも1手2万ノードで指した。時間に関する係数は第3世代用にそろえた。

候補の記号の先頭の文字は評価関数を表す。Cは学習後に序中盤の駒位置表を補正した旧型、Gは第3世代である。
数字は、v2.6.0の値を使った[係数の群](direct-screlu-parameter-groups.md)の番号の和である。
和からどの群を替えたかが一意に分かるよう、探索順の遅い手を浅く読む処理（late move reductions）を1、枝刈りと探索開始局面（根）での処理を2、手の並べ替えと評価値の補正を4、静止探索を8とした。
この対局で替えた群の番号の和は1＋2＋8＝11である。

## コマンドライン

対局記録と重みを置いた主作業ツリーのルートから実行する。
[ビルド手順](direct-screlu-depth-by-search-parameters.md#コマンドライン)に従って係数を切り替えられる実行ファイルを作り、`tuner`という名前で、コマンドの `--candidate` に指定したパスに置く。
`EvalFile`には、エンジンの節に示すSHA-256と一致する重みのパスを指定する。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器は`--baseline`で指定したコミットから、基準のエンジンをオフラインで最大4並列でビルドする。

結果の節に示すペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算する。
`pairs`に保存した記録のうち、`category`が`null`でない有効ペアを対象に、候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-groups-corrected-11-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 15-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-groups-corrected-11-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --candidate-option Tune_LmrDivisor=201 \
  --candidate-option Tune_LmrHistoryThreshold=631 \
  --candidate-option Tune_LmrHistoryScale=109 \
  --candidate-option Tune_LmrMaxReduction=7 \
  --candidate-option Tune_LmrBase=17 \
  --candidate-option Tune_LmrOffset=196 \
  --candidate-option Tune_LmrNonImproving=3 \
  --candidate-option Tune_LmrPvReduction=132 \
  --candidate-option Tune_LmrTtPv=42 \
  --candidate-option Tune_LmrTtPvBase=5 \
  --candidate-option Tune_LmrTtPvPv=31 \
  --candidate-option Tune_LmrTtPvValue=97 \
  --candidate-option Tune_LmrTtPvDepth=35 \
  --candidate-option Tune_LmrTtPvDepthCutNode=193 \
  --candidate-option Tune_LmrCorrection=40 \
  --candidate-option Tune_LmrCutNode=361 \
  --candidate-option Tune_LmrCutNodeNoTtMove=190 \
  --candidate-option Tune_LmrTtCapture=1 \
  --candidate-option Tune_LmrCutoffCount=51 \
  --candidate-option Tune_LmrCutoffCountMany=228 \
  --candidate-option Tune_LmrCutoffCountAllNode=196 \
  --candidate-option Tune_LmrTtMove=474 \
  --candidate-option Tune_LmrAlphaEval=1 \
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
  --candidate-option Tune_DeltaMargin=78 \
  --candidate-option Tune_QsearchSeeMargin=83 \
  --candidate-option Tune_QsearchMoveLimit=8 \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 4 \
  elo --pairs 200
dir=data/matches/direct-screlu-groups-corrected-11-vs-30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補も同じコミットからビルドした。基準は第3世代用の既定値を使い、候補だけは係数を指定できるようにCargoの `--features tuning` を使った。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数と対局者の記号 | 重みのSHA-256 |
|---|---|---|
| 候補 | 学習後に序中盤の駒位置表を補正した旧型の重み（C11） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には15〜18番のコアを使い、同時に最大4局を進めた。
経過時間は対局実行器が記録した開始から終了までの時間で、各局の思考時間を合算していない。ほかの測定も並行していたため、この時間では探索速度を比較しない。

開始手順の生成に使う乱数の種を`6813220000000`とした。ペアごとに生成した手順で初期局面から進め、同じ局面から先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
4,096手の上限で打ち切った局があれば、そのペアを破棄し、2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアの総得点をその対局数で割って得点率を求めた。
各ペアを観測単位として、[棋力測定の手引き](../../guides/sprt.md#統計的手続き)に従い、得点率とその95%信頼区間を棋力差に換算した。
ペンタノミアル度数は2局分の合計得点でペアを分類したものである。候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の勝敗と得点率 | 262勝136敗0分、得点率65.83% |
| ペンタノミアル度数 | `[18, 0, 100, 0, 81]` |
| 棋力差と95%信頼区間 | +113.9 Elo（+81.0〜+148.9 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 1,411.7秒 |

両者とも開始手順の後はすべての手番で深さ1以上の探索を完了した。
C11の1手で、2万ノードを使い切る前に探索の深さが上限の256手に達した。
該当する手を指した後も対局を続けた。下表の手数には開始手順を含めた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ256 | 64 | 1 | 候補 | 497手目 `4h4i` |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が勝った。
ペアの破棄が成績に及ぼす影響を調べるため、決着した局の結果はそのままにして200ペア全400局の得点率を計算し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は65.75%、勝ちとしたときは66.00%だった。

## 結論

基準のJに対するC11の棋力差は+113.9 Eloと推定された。
95%信頼区間の下限は0を上回り、この条件ではC11がJに勝ち越した。
打ち切った局の扱いを変えてもC11の勝ち越しは変わらなかった。
