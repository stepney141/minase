# 同点の手の順序に使う表だけを補正した旧型と教師ファイル30本を標準レシピv4で学んだ重みとの対局

## 目的

第1層から直接出力を求める旧型では、局面の採点に使う駒位置表を[探索で手を読む順序](direct-screlu-secondary-key.md)にも使う。
教師ファイル30本を標準レシピv4で学んだ重みを相手に、同点の手の順序に使う表だけを補正したときの成績を調べた。

[旧型で学習後に行った補正](direct-screlu-correction-by-piece.md)は序中盤用の駒位置表を変更している。補正前をU、補正後をCとする。
敵駒を取らない手を静かな手と呼ぶ。候補のUCでは、局面を先読みせずに採点する静的評価にUを使い、探索中に静かな手の点数が同じになったときだけCの表で順序を決めた。
静的評価に使う表の違いは、評価値を使った探索履歴の更新や枝刈りにも影響し得る。

基準のJには[第3世代と同じ構造と標準レシピv4で、旧型と同じ教師ファイル30本を学んだ重み](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)を使った。
両者の1手の探索を2万ノードまでとし、[補正前のUとJ](nnue-archive-unadjusted-vs-jcsa30-v4-nodes20000.md)および[補正後のCとJ](nnue-archive-corrected-vs-jcsa30-v4-nodes20000.md)の対局と同じ開始手順を使った。

## コマンドライン

対局記録と重みがある主作業ツリーのルートから実行する。
[同点の手を比較する実装の検証](direct-screlu-secondary-key.md#コマンドライン)に従って、候補用の `order-c` を用意する。
下の `--candidate` の指定には測定機のパスを使っている。作り直した場合は `--protocol usi` を残し、実行ファイルの絶対パスを差し替える。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器は基準のエンジンを指定したコミットからオフラインで最大4並列でビルドする。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で保存した対局を再集計する際は、`summary.json`から対局実行器の経過時間（並列分は重複せず）を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、下表のSHA-256と一致する重みを置いたパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-eval-u-order-c-vs-jcsa30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-eval-u-order-c-vs-jcsa30-v4-nodes20000 --seed 6813004000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/quiet-order/order-c --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-eval-u-order-c-vs-jcsa30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い。
候補は同じコミットから作り、静かな手の点数が同じときに順序を決める表を静的評価の表と別にした。
この表は候補の実行ファイルに組み込んだため、下表の重みは静的評価の表を含む `EvalFile` を指す。
実行ファイルのSHA-256は、候補が`8ef4ef63c5f5f2e41d4441ee01b0342d23875313225fd19665faf8fe0a2ec9c2`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 同点の比較用の表を補正した旧型（UC） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | 旧型と同じ教師ファイル30本を標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
ほかの測定と並行したため、結果の表に示した経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
ペアの2局のうち少なくとも1局が4,096手で打ち切りになった場合は、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 196勝201敗3分、得点率49.38% |
| ペンタノミアル度数 | `[50, 1, 100, 2, 47]` |
| 棋力差と95%信頼区間 | −4.3 Elo（−38.2〜+29.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間（並列分は重複せず） | 900.4秒 |

開始手順を含めて、第84ペア第1局で候補が指した567手目の`2h1h`、第186ペア第2局で候補が指した638手目の`1f1g`と640手目の`1g1f`では、2万ノードに達する前に深さの上限の256手まで読んだ。
これらの手を指した対局も集計に含めた。

## 結論

同点の手の順序に使う表だけを補正したUCの棋力差は、基準のJに対して−4.3 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
