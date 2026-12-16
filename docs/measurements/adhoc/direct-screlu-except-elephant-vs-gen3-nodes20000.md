# 未成の酔象を除いて補正した旧型と第3世代の対局

## 目的

旧型は第1層から直接出力を求める構造の評価関数で、学習後に序中盤の駒位置表に補正を加えている。
[旧型の駒位置表の補正](direct-screlu-correction-by-piece.md)から未成の酔象だけを外した場合の棋力を調べた。
候補としてCEと記した重みは、[旧型の補正前の重み](nnue-archive-unadjusted-vs-gen3-nodes20000.md)を基に、序中盤の駒位置表の補正を未成の酔象以外の点数にだけ加えたものである。
この補正は自分と相手の駒の両方に適用した。
基準のGは、教師ファイル129本で学んだ第3世代の重みである。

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
test ! -e data/matches/direct-screlu-except-elephant-vs-gen3-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-except-elephant-vs-gen3-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/elephant/out/e532fccee7a3c91e88d94c14492e362f2d8819c0af87fd789788568201c11a68.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/direct-screlu-except-elephant-vs-gen3-nodes20000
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
Gには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのは特徴量名と2つのハッシュで、学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 未成の酔象を除いて補正した旧型（CE） | `e532fccee7a3c91e88d94c14492e362f2d8819c0af87fd789788568201c11a68` |
| 基準 | 第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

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
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 234勝165敗1分、得点率58.63% |
| ペンタノミアル度数 | `[35, 0, 95, 1, 69]` |
| 棋力差と95%信頼区間 | +60.5 Elo（+26.2〜+96.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間 | 992.6秒 |

開始手順を含めて数えると、第80ペア第2局の255手目の基準の着手`12i12h`と第80ペア第2局の261手目の基準の着手`11i11h`と第80ペア第2局の265手目の基準の着手`7i7h`では、深さ1の探索を終える前に2万ノードに達した。
これらの手には、深さ1まで読み終えたときの評価値がない。
手数の上限に達しない限り対局を最後まで続け、勝敗の集計に含めた。

## 結論

基準のGに対する候補のCEの棋力差は+60.5 Eloと推定された。
95%信頼区間の下限も0を上回った。
未成の酔象を除いて補正した場合は、第3世代に対して勝ち越した。
酔象の補正の寄与を切り分けるには、同じ相手と開始手順で、ほかの駒の補正を変えずに酔象の補正だけを替えた成績と比べる必要がある。
