# 補正前の旧系列と旧系列と同じ教師30本で学んだ重みの対局（U 対 J）

## 目的

第3世代と旧系列の得点率の差が、旧系列の学習後に駒位置表を補正するとどれだけ変わるかを調べた。2種類の相手に、それぞれ第3世代と旧系列の補正前後の3種類を当てた。
今回は、候補に学習後の駒位置表の補正を施す前の旧系列の評価関数（U）、基準に旧系列と同じ教師30本から第3世代の構造と標準レシピv4で学んだ評価関数（J）を使って1手2万ノードで対局させた。
探索と時間配分の係数は両者とも第3世代用の値にそろえた。

## コマンドライン

対局記録と重みを保存したリポジトリのルートから実行する。
[係数の切り替えに使った実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を用意する。ビルドした `$out/release/minase` を、次のコマンドで候補として指定する `tuner` のパスに配置する。
両エンジンを起動して記録を取る対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
基準のエンジンは指定したコミットからオフラインで最大4並列でビルドする。
ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間（並列分は重複せず）を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、「エンジン」節の表に示したSHA-256と一致する重みを置いたパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-opponents-uncorrected-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-opponents-uncorrected-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/direct-screlu-opponents-uncorrected-vs-30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補は同じ版で係数を指定できる`tuning`機能を有効にした。候補でも初期値を使い、係数の変更は指定しなかった。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 駒位置表の初期値に駒の価値を使って学習した旧系列の評価関数（U） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | v2.6.0の教師30本を第3世代の構造と標準レシピv4で学んだ評価関数（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
ほかの測定と並行したため、結果に示す経過時間は記録にとどめ、探索速度の比較には使わない。

対局実行器が出力した乱数の種は `seed: 6813220000000` だった。同じ開始手順で先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt-reference.md#固定局数eloの推定)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の成績 | 184勝209敗5分、得点率46.86% |
| ペンタノミアル度数 | `[42, 2, 123, 3, 29]` |
| 棋力差と95%信頼区間 | −21.9 Elo（−51.1〜+7.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の累計経過時間 | 1,082.5秒 |

開始手順を含めて数えると、第117ペア第2局で候補が指した420手目の`5c5b`は、2万ノードより先に探索の深さの上限である256手に達した。
この局も規定どおり終局し、集計に含めた。

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が勝った。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は46.88%、勝ちとしたときは47.13%だった。

## 結論

基準のJに対するUの棋力差は−21.9 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
