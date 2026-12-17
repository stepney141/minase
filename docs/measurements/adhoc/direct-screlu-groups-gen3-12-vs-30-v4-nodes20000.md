# 第3世代で探索係数を2群だけv2.6.0の値に戻した対局（G12 対 J）

## 目的

評価関数によって探索係数の効果がどう変わるかを調べた。
[探索係数83項目を4群に分けた調査](direct-screlu-groups-on-recorded-positions.md)と同様に、群ごとにv2.6.0の重みで調整した値か、第3世代用の値かを選んだ。
4群で計16通りの組み合わせを、旧型の補正版と第3世代でそれぞれ試した。

全条件で対戦相手をJに固定した。Jの評価関数は、[旧型の補正版](../../plans/archived/direct-screlu-evaluation.md)と同じ教師ファイル30本で学習した。
Jには[第3世代と同じ構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)を使った。
Jの探索係数は第3世代向けに調整した値に固定した。

この対局の候補G12には、教師ファイル129本で学んだ第3世代の重みを使った。
比較する探索係数83項目のうち、「手の並べ替えと評価値の補正」「静止探索」の2群に属する計26項目をv2.6.0の値に替え、残る57項目は第3世代用の値のままにした。
時間配分の影響を除くため、両者とも1手2万ノードで指した。時間に関する係数は第3世代用にそろえた。

候補の記号の先頭の文字は評価関数を表す。Cは学習後に序中盤の駒位置表を補正した旧型、Gは第3世代である。
数字は、v2.6.0の値を使った[係数の群](direct-screlu-parameter-groups.md)の番号の和である。
和からどの群を替えたかが一意に分かるよう、探索順の遅い手を浅く読む処理（late move reductions）を1、枝刈りと探索開始局面（根）での処理を2、手の並べ替えと評価値の補正を4、静止探索を8とした。
この対局で替えた群の番号の和は4＋8＝12である。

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
test ! -e data/matches/direct-screlu-groups-gen3-12-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-groups-gen3-12-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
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
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-groups-gen3-12-vs-30-v4-nodes20000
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
| 候補 | 教師ファイル129本で学んだ第3世代の重み（G12） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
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
| ペア数 | 有効199、破棄1 |
| 候補の勝敗と得点率 | 150勝247敗1分、得点率37.81% |
| ペンタノミアル度数 | `[68, 1, 110, 0, 20]` |
| 棋力差と95%信頼区間 | −86.4 Elo（−119.0〜−55.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 1,055.9秒 |

開始手順の後の全手番で探索の終了条件を調べたところ、次の2手で深さの上限に達したか、深さ1に届かなかった。
一方は2万ノードに届く前に深さの上限の256手に達し、もう一方は深さ1を読み終える前に2万ノードを使い切った。後者には読み終えた深さに対応する評価値がない。
該当する手を指した後も対局を続け、勝敗を他の対局と同じ条件で集計した。下表の手数には開始手順を含めた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ256 | 87 | 2 | 候補 | 606手目 `3a2b` |
| 深さ1未満 | 28 | 2 | 候補 | 168手目 `10e10f` |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
ペアの破棄が成績に及ぼす影響を調べるため、決着した局の結果はそのままにして200ペア全400局の得点率を計算し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は37.63%、勝ちとしたときは37.88%だった。

## 結論

基準のJに対するG12の棋力差は−86.4 Eloと推定された。
この条件ではG12がJに負け越し、棋力差の95%信頼区間の上限も0を下回った。
打ち切った1局をG12の勝ちとみなしても、全400局の得点率は37.88%で、G12の負け越しは変わらなかった。
