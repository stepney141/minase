# 第3世代の重みで手の並べ替えに使う係数16項目をv2.6.0用に替えたときの棋力

## 目的

[探索係数83項目を4群に分けた調査](direct-screlu-groups-in-play.md)を受け、群4のうち手の並べ替えに使う16項目だけを替えると、同じ重みを使う相手に対する得点率が変わるかを調べた。
両者の評価関数に[第3世代の重み](direct-screlu-archived-recipes.md)を使った。

記号のGは第3世代を表す。基準の記号の数字は、v2.6.0の値を使う群の[番号の和](direct-screlu-groups-in-play.md)である。
群の番号は1、2、4、8なので、全群にv2.6.0の値を使うと15、全群に第3世代用の値を使うと0になる。
候補の記号「G順」の末尾の「順」は、係数を替えた処理が手の並べ替えであることを示す。

基準のG0には第3世代用の探索係数を使った。候補のG順では、[群4の23項目](direct-screlu-parameter-groups.md)のうち手の並べ替えに使う16項目だけをv2.6.0用に替えた。
残りの67項目と時間配分の係数は両者でそろえ、1手2万ノードで対局した。

## コマンドライン

対局は、`data/strength-20261213` のあるリポジトリ本体のルートから実行する。対局記録の出力先には未作成のディレクトリを指定する。
対局の進行と集計にはminase 3.4.0の対局実行器を使う。ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。

対局する両者には[係数を切り替えられる実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を使う。ファイル名を`tuner`とし、以下のコマンドにあるパスに置く。
`tuner`の既定値は第3世代用なので、`Tune_`で始まるオプションはv2.6.0の値を使う項目だけに指定する。
指定する項目数は基準で0、候補で16である。
`EvalFile`には「エンジン」節の表に示したSHA-256と一致する重みを指定する。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
末尾の2つの`jq`コマンドのうち、1つ目で`summary.json`の経過時間を秒に換算する。2つ目で、手数上限による打ち切りを含むペア（`category`が`null`）を除き、候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-switch-ordering-on-gen3-nodes20000
compute taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-switch-ordering-on-gen3-nodes20000 --seed 6813360000000 \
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
  --baseline "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-switch-ordering-on-gen3-nodes20000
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

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`のminaseで、探索係数を起動時に指定できる`tuning`機能を有効にしてビルドした。両者に同じ実行ファイルと重みを使った。

| ファイル | SHA-256 |
|---|---|
| 実行ファイル | `6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7` |
| 第3世代の重み | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日から2026年12月18日にかけて、Intel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
経過時間は、同時に進めた対局の時間を重複して数えていない。ほかの測定とも並行したため、探索速度を比較する指標にはならない。

乱数の種を`6813360000000`とし、初期局面から無作為に8〜12手進める開始手順を200通り作った。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
1局の手数上限を4,096手とし、打ち切った局を含むペアは両局とも棋力差の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、2局での候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 195勝191敗12分、得点率50.50% |
| ペンタノミアル度数 | `[47, 5, 92, 7, 48]` |
| 棋力差と95%信頼区間 | +3.5 Elo（−30.5〜+37.5 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間 | 993.2秒 |

各手番の探索の深さを調べたところ、開始手順の後は両者ともすべての手番で深さ1以上の探索を終えた。上限の深さ256に達した手番はなかった。

打ち切りの影響を確かめるため、除外した局を含む400局の得点率の範囲も求めた。
破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は50.25%、勝ちとしたときは50.50%だった。

## 結論

基準のG0に対するG順の棋力差は+3.5 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
