# 未成の酔象だけを補正した旧型と、同じ教師30本で学んだ第3世代型の対局

## 目的

旧型は第1層から直接出力を求める構造の評価関数で、学習後に序中盤の駒位置表に[補正を加えている](direct-screlu-correction-by-piece.md)。
未成の酔象の点数だけを補正した場合の棋力を調べた。
候補としてUEと記した重みは、[旧型の補正前の重み](nnue-archive-unadjusted-vs-gen3-nodes20000.md)を基に、序中盤の駒位置表の補正を未成の酔象の点数だけに加えたものである。
この補正は自分と相手の駒の両方に適用した。
基準のJは、候補と同じ教師ファイル30本を使って、第3世代の構造と標準レシピv4で学んだ重みである。

探索速度の差による影響を抑えるため、1手に読む量の上限をどちらも2万ノードにそろえた。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
以下のパスは測定機での例である。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4並列でビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-only-elephant-vs-jcsa30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-only-elephant-vs-jcsa30-v4-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/elephant/out/5d3bd09cb9a4111803cfd69d1d052c118157a5d0d92c2ff31aa747e139ef2d0b.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-only-elephant-vs-jcsa30-v4-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、評価関数の重みだけを替えた。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 未成の酔象だけを補正した旧型（UE） | `5d3bd09cb9a4111803cfd69d1d052c118157a5d0d92c2ff31aa747e139ef2d0b` |
| 基準 | 教師30本で学んだ評価関数（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読み（`Ponder`）と投了を無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には論理CPUの13〜18番を使い、同時に最大6局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとし、対局数はあらかじめ200ペアに固定した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。
得点分布を示すペンタノミアル度数には2局の合計得点を使う。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 207勝190敗1分、得点率52.14% |
| ペンタノミアル度数 | `[40, 1, 109, 0, 49]` |
| 棋力差と95%信頼区間 | +14.8 Elo（−17.4〜+47.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間 | 909.1秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は51.88%、勝ちとしたときは52.13%だった。

## 結論

基準のJに対する候補のUEの棋力差は+14.8 Eloと推定された。
95%信頼区間は0を含んだ。
未成の酔象だけを補正した場合は、同じ教師で学んだ第3世代型に対して優劣がはっきりしなかった。
酔象の補正の寄与を切り分けるには、同じ相手と開始手順で、ほかの駒の補正を変えずに酔象の補正だけを替えた成績と比べる必要がある。
