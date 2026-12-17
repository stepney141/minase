# 第3世代で探索係数を2群だけv2.6.0の値に戻した対局（G3 対 J）

## 目的

評価関数によって探索係数の効果がどう変わるかを調べた。
[探索係数83項目を4群に分けた調査](direct-screlu-groups-on-recorded-positions.md)と同様に、群ごとにv2.6.0の重みで調整した値か、第3世代用の値かを選んだ。
4群で計16通りの組み合わせを、旧型の補正版と第3世代でそれぞれ試した。

全条件で対戦相手をJに固定した。Jの評価関数は、[旧型の補正版](../../plans/archived/direct-screlu-evaluation.md)と同じ教師ファイル30本で学習した。
Jには[第3世代と同じ構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)を使った。
Jの探索係数は第3世代向けに調整した値に固定した。

この対局の候補G3には、教師ファイル129本で学んだ第3世代の重みを使った。
比較する探索係数83項目のうち、「探索順の遅い手を浅く読む処理」「枝刈りと探索開始局面での処理」の2群に属する計57項目をv2.6.0の値に替え、残る26項目は第3世代用の値のままにした。
時間配分の影響を除くため、両者とも1手2万ノードで指した。時間に関する係数は第3世代用にそろえた。

候補の記号の先頭の文字は評価関数を表す。Cは学習後に序中盤の駒位置表を補正した旧型、Gは第3世代である。
数字は、v2.6.0の値を使った[係数の群](direct-screlu-parameter-groups.md)の番号の和である。
和からどの群を替えたかが一意に分かるよう、探索順の遅い手を浅く読む処理（late move reductions）を1、枝刈りと探索開始局面（根）での処理を2、手の並べ替えと評価値の補正を4、静止探索を8とした。
この対局で替えた群の番号の和は1＋2＝3である。測定記録のファイル名と対局の保存先では数字を2桁にそろえ、G3には03を使った。

## コマンドライン

対局記録と重みを置いた主作業ツリーを使い、そのルートから実行する。
[ビルド手順](direct-screlu-depth-by-search-parameters.md#コマンドライン)に従って係数を切り替えられる実行ファイルを作り、`tuner`という名前で、コマンドの `--candidate` に指定したパスに置く。
`EvalFile`には、エンジンの節に示すSHA-256と一致する重みのパスを指定する。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器は`--baseline`で指定したコミットから、基準のエンジンをオフラインで最大4並列でビルドする。

結果の節で示すペアの得点分布（ペンタノミアル度数）、棋力差、95%信頼区間、異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算する。
`pairs`に保存した記録のうち、`category`が`null`でない有効ペアを対象に、候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-groups-gen3-03-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-groups-gen3-03-vs-30-v4-nodes20000 --seed 6813220000000 \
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
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-groups-gen3-03-vs-30-v4-nodes20000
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
| 候補 | 教師ファイル129本で学んだ第3世代の重み（G3） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
経過時間は対局実行器が記録した開始から終了までの時間で、各局の思考時間を合算していない。ほかの測定も並行していたため、この時間では探索速度を比較しない。

開始手順の生成に使う乱数の種を`6813220000000`とした。ペアごとに生成した手順で初期局面から進め、同じ局面から先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
4,096手の上限で打ち切った局があれば、そのペアを破棄し、2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペア数の2倍で割って得点率を求めた。
各ペアを観測単位として、[固定局数での推定方法](../../guides/sprt-reference.md#固定局数eloの推定)に従い、得点率とその95%信頼区間を棋力差（Elo）に換算した。
ペンタノミアル度数は2局分の合計得点でペアを分類したものである。候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 169勝230敗1分、得点率42.38% |
| ペンタノミアル度数 | `[59, 1, 111, 0, 29]` |
| 棋力差と95%信頼区間 | −53.4 Elo（−85.8〜−21.9 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 1,053.9秒 |

開始手順の後の全手番で、探索を終えたときの深さを確認した。
Jの7手は、2万ノードを使い切る前に探索の深さが上限の256手に達した。
G3の1手では、深さ1の探索を終える前に2万ノードを使い切ったため、探索を完了した深さに対応する評価値がない。
このような手の後も対局を続け、勝敗は他の対局と同じ条件で集計した。手数は開始手順を含めて数えた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ256 | 92 | 2 | 基準 | 353手目 `3l2l` |
| 深さ256 | 180 | 2 | 基準 | 389手目 `1h1g`、393手目 `1h1g`、401手目 `1f1h`、405手目 `1f1h`、409手目 `1g1f`、413手目 `1g1f` |
| 深さ1未満 | 56 | 2 | 候補 | 174手目 `8e8f` |

## 結論

基準のJに対するG3の棋力差は−53.4 Eloと推定された。
この条件ではG3がJに負け越し、棋力差の95%信頼区間の上限も0を下回った。
