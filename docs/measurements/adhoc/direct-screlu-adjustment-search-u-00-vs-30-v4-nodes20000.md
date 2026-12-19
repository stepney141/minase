# 補正前の旧型と教師30本で学習した重みの対局（U0 対 J）

## 目的

駒位置表の補正によって、探索係数を第3世代用からv2.6.0の値に替えたときの効果が変わるかを調べるため、候補を共通の相手Jと1手2万ノードで対局させた。
候補のU0には、[駒位置表の補正を調べた対局](direct-screlu-fixed-psqt.md)の補正前の旧型を使った。
旧型は駒の価値で駒位置表を初期化して学習した。ここでは学習後の補正を加えていない。
基準のJには、[v2.6.0の教師30本を第3世代の構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)と第3世代用の探索係数を使った。

記号の末尾は、[探索係数を4群に分けた調査](direct-screlu-groups-on-recorded-positions.md)での組み合わせの番号である。
0は[4群すべて](direct-screlu-parameter-groups.md)に第3世代用の値を使う。

## コマンドライン

主作業ツリーのルートから実行する。新たに対局するときは、記録の出力先にまだ存在しないディレクトリを指定する。
[係数の切り替えに使った実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を用意し、下のコマンドの`tuner`の位置に置く。
`EvalFile`には、エンジンの表に示したSHA-256と一致する重みを指定する。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
基準のエンジンは指定したコミットからオフラインでビルドする。並列数の上限は4とした。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間（並行した時間は1回だけ計上）を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-adjustment-search-u-00-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-adjustment-search-u-00-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-adjustment-search-u-00-vs-30-v4-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`からビルドした。
係数だけを替えた条件間で候補の実行ファイルをそろえるため、候補では係数を指定できる`tuning`機能を有効にした。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 旧型の評価関数。駒の価値で駒位置表を初期化して学習し、学習後の補正を加えていない（U0） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | v2.6.0の教師30本を第3世代の構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
ほかの測定と並行したため、結果の表に記した経過時間は探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813220000000`とした。
各開始手順について、同じ局面から先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差は候補から基準を引いた値であり、正の値は候補の勝ち越しを示す。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 184勝209敗5分、得点率46.86% |
| ペンタノミアル度数 | `[42, 2, 123, 3, 29]` |
| 棋力差と95%信頼区間 | −21.9 Elo（−51.1〜+7.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 910.1秒 |

開始手順を含めて数えると、候補が第117ペア第2局の420手目に指した`5c5b`では、探索量が2万ノードに達する前に深さの上限である256手に達した。
この手を指した局も集計に含めた。

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が勝った。
打ち切りが得点率に及ぼす影響を調べるため、破棄したペアも集計に戻した。
打ち切った1局を候補の負けとしたときの全400局の得点率は46.88%、勝ちとしたときは47.13%だった。

## 結論

基準のJに対するU0の棋力差は−21.9 Eloと推定された。
打ち切った局の結果をどちらの勝ちと仮定しても候補の得点率は50%を下回るが、有効ペアから求めた棋力差の95%信頼区間は0を含み、この条件で優劣を特定できなかった。
