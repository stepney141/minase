# 公開版v2.6.0の重みで第3世代の探索係数を使った対局（V0 対 J）

## 目的

旧系列の探索係数を調整したときの重みVと、別に学習して駒の位置に応じた点数を補正した重みCとで、探索係数を替えたときに得点率がどれだけ変わるかを比べた。
今回はVを使い、Cを調べた[探索係数を4群に分けた対局](direct-screlu-groups-in-play.md)と相手J、開始手順、先後をそろえた。
両者とも1手2万ノードで指し、時間配分の係数は変えなかった。

候補のV0のVは[探索係数を調整した時点の重み](../time-instability-scaling/time-instability-scaling.md)を表し、公開版v2.6.0の重みと一致する。
数字は、v2.6.0の値に替えた[探索係数の群](direct-screlu-parameter-groups.md)の番号を足した値である。
探索順の遅い手を浅く読む処理を1、枝刈りと根の探索を2、手の並べ替えと評価補正を4、静止探索を8とした。
V0ではどの群も替えず、第3世代用の値をそのまま使ったため、番号を0とした。
基準のJには、[旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)と第3世代用の探索係数を組み合わせて使った。

## コマンドライン

対局記録と重みを保存したリポジトリのルートから実行する。
[係数の切り替えに使った実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を用意し、ビルドした `$out/release/minase` を `tuner` という名前で `data/strength-20261213/resume-20261214/parameter-play/` に置く。

両エンジンを起動して結果を記録する対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
`--baseline`で指定したコミットから、対局実行器が基準のエンジンをオフラインで最大4並列でビルドする。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、エンジンの節に示すSHA-256と一致する重みのパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-v260-groups-00-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-v260-groups-00-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-v260-groups-00-vs-30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補も同じコミットからビルドした。候補では起動後に探索係数を指定できる `tuning` 機能を有効にし、探索係数には初期値を使った。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数と対局者の記号 | 重みのSHA-256 |
|---|---|---|
| 候補 | 公開版v2.6.0の評価関数（V0） | `2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
複数の対局が同時に進んだ時間は、対局実行器の経過時間に一度だけ計上した。ほかの測定も並行していたので、探索速度の比較には使わない。

対局実行器が出力した乱数の種は `seed: 6813220000000` だった。同じ開始手順で先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局を4,096手で打ち切った場合は、そのペアの2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt-reference.md#固定局数eloの推定)。
棋力差が正ならV0がJを上回る。ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 194勝205敗1分、得点率48.63% |
| ペンタノミアル度数 | `[48, 0, 109, 1, 42]` |
| 棋力差と95%信頼区間 | −9.6 Elo（−42.1〜+22.8 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 898.9秒 |

## 結論

基準のJに対するV0の棋力差は−9.6 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
