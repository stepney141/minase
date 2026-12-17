# 第3世代の探索係数を調べるための対局（G0 対 J）

## 目的

評価関数ごとに探索係数の効果を調べるため、[係数を4群に分けた調査](direct-screlu-groups-on-recorded-positions.md)と同じ組み合わせで、共通の相手Jに対する成績を比べる。
この対局では候補に第3世代の重みを使い、第3世代用の探索係数をそのまま使った。
時間配分の係数は変えず、両者とも1手2万ノードで指した。

候補の記号G0の先頭の文字は評価関数を表す。Cは旧型の補正版、Gは第3世代である。
数字は、v2.6.0の値を使った[係数の群](direct-screlu-parameter-groups.md)の番号の和である。
探索順の遅い手を浅く読む処理を1、枝刈りと根の探索を2、手の並べ替えと評価補正を4、静止探索を8とし、どの群も替えない場合を0とした。
基準のJは、[旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)と、第3世代用の探索係数を組み合わせた。

## コマンドライン

対局記録と重みを置いた主作業ツリーのルートから実行する。
[係数の切り替えに使った実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を`tuner`という名前で下記のパスに置く。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
`--baseline`で指定したコミットから、基準のエンジンをオフラインで最大4並列でビルドする。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、エンジンの節に示すSHA-256と一致する重みのパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-groups-gen3-00-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-groups-gen3-00-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/direct-screlu-groups-gen3-00-vs-30-v4-nodes20000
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
| 候補 | 教師ファイル129本で学んだ第3世代の評価関数（G0） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
経過時間は並列で進めた対局の時間を重複して数えていない。ほかの測定も並行していたので、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813220000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
1局でも4,096手で勝敗が決まらなければ、そのペアの2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 185勝214敗1分、得点率46.38% |
| ペンタノミアル度数 | `[59, 0, 96, 1, 44]` |
| 棋力差と95%信頼区間 | −25.2 Elo（−60.2〜+9.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 1,254.1秒 |

3手は、2万ノードを使い切る前に探索の深さが上限の256手に達した。
いずれも対局を続け、勝敗の集計に含めた。手数は開始手順を含めて数えた。

| 探索の深さ | ペア | 局 | 対局者 | 手数と指し手 |
|---|---:|---:|---|---|
| 深さ256 | 37 | 1 | 候補 | 543手目 `2j3k2j` |
| 深さ256 | 93 | 2 | 候補 | 466手目 `9b10b` |
| 深さ256 | 153 | 2 | 基準 | 289手目 `9l8k` |

## 結論

基準のJに対するG0の棋力差は−25.2 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
