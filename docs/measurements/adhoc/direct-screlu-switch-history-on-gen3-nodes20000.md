# 第3世代の重みで手の並べ替えと評価値の補正に使う係数23項目をv2.6.0用に替えたときの棋力

## 目的

同じ重みを使う相手との対局で、探索係数を1群だけ替えた効果を調べた。
両者の評価関数に[第3世代の重み](direct-screlu-archived-recipes.md)を使った。
記号のGは第3世代を表す。末尾の数字は、v2.6.0の値を使う群の[番号の和](direct-screlu-groups-in-play.md#エンジン)である。
群の番号は1、2、4、8なので、全群にv2.6.0の値を使うと15、全群に第3世代用の値を使うと0になる。

基準のG0には第3世代用の探索係数を使った。候補のG4では、[探索係数の4群](direct-screlu-parameter-groups.md)のうち群4の23項目だけをv2.6.0用に替えた。
したがって、G0から群4を替えた候補をG4と呼ぶ。持ち時間は設けず、時間配分の係数は両者でそろえ、1手2万ノードで対局した。

## コマンドライン

重みを用意し、主作業ツリーのルートから実行する。対局記録の出力先には未作成のディレクトリを指定する。
対局の実行と集計にはminase 3.4.0の対局実行器を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。

対局する両者には[係数を切り替えられる実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を使う。このファイルを次のコマンドにある`tuner`のパスに置く。
`tuner`の既定値は第3世代用なので、`Tune_`で始まるオプションはv2.6.0の値を使う項目だけに指定する。
`EvalFile`には「エンジン」節の表に示したSHA-256と一致する重みを指定する。

結果の表に記すペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
最初の`jq`コマンドで`summary.json`の経過時間を秒に換算する。次のコマンドで`category`が`null`のペアを除き、候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-switch-history-on-gen3-nodes20000
compute taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-switch-history-on-gen3-nodes20000 --seed 6813360000000 \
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
  --baseline "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/direct-screlu-switch-history-on-gen3-nodes20000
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

対局用のエンジンはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`で`tuning`機能を有効にしてビルドした。両者に同じ実行ファイルと重みを使った。

| ファイル | SHA-256 |
|---|---|
| 実行ファイル | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` |
| 第3世代の重み | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読み（ponder）は無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、結果の表に記した経過時間は探索速度の比較には使わない。

乱数の種を`6813360000000`とし、初期局面から無作為に8〜12手進めた。
先後の影響を抑えるため、同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局が4,096手で打ち切りになったペアは、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[ペアを観測単位とし、得点率とその95%信頼区間を棋力差（Elo）に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、先後2局での候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 153勝222敗23分、得点率41.33% |
| ペンタノミアル度数 | `[67, 10, 80, 9, 33]` |
| 棋力差と95%信頼区間 | −60.8 Elo（−96.7〜−26.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は1回だけ計上） | 879.6秒 |

無作為に進めた開始手順の後は両者ともすべての手番で深さ1以上の探索を終えた。上限の深さ256に達した手番はなかった。

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
打ち切りの影響を調べるため、破棄したペアも含めて得点率を計算し直した。打ち切った1局を候補の負けとしたときの全400局の得点率は41.13%、勝ちとしたときは41.38%だった。

## 結論

基準のG0に対するG4の棋力差は−60.8 Eloと推定された。
この対戦だけで求めた95%信頼区間の上限は0を下回った。複数の係数群を同時に比較するための補正は、この区間には加えていない。
