# nnue-archive-unadjusted-vs-gen3-nodes20000

## 目的

旧系列の[補正版と第3世代の対局](direct-screlu-corrected-vs-gen3-nodes20000.md)と同じ条件で、補正前の重みが第3世代に対してどの程度の成績を収めるかを調べた。
[評価関数の後段の構造](../../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)は、旧系列では直接出力型で、第3世代では全結合層を重ねた`LayerStack`である。
Uは旧系列の駒位置表を駒の価値で初期化し直して学んだ評価関数で、序中盤の点数は学習後に補正していない。
Gは第3世代の教師129本で学んだ評価関数を指す。
比較条件の背景は[旧系列の駒位置表を初期化し直した実験](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)と[第3世代の重みの照合](direct-screlu-generation-matches.md#エンジン)に記した。

候補をU、基準をGとし、1手の探索を両者とも2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
以下に示すパスは測定機でのものである。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局を進め、結果を集計するのはminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4ジョブを使ってビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の累計経過時間を秒に換算し、`pairs`内の有効ペアから候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-unadjusted-vs-gen3-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 17-19 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-unadjusted-vs-gen3-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 3 \
  elo --pairs 200
dir=data/matches/nnue-archive-unadjusted-vs-gen3-nodes20000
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
Gには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、入力特徴量の名前を`P`から`A`に変更した重みを使った。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 補正前の旧系列（U） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | 第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月16日にIntel(R) Core(TM) Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には17〜19番のコアを使い、同時に最大3局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
勝敗にかかわらず200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として、得点率とその95%信頼区間を[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
表のペンタノミアル度数は、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 204勝194敗2分、得点率51.25% |
| ペンタノミアル度数 | `[42, 1, 109, 1, 47]` |
| 棋力差と95%信頼区間 | +8.7 Elo（−23.5〜+41.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の累計経過時間 | 1,767.9秒 |

第81ペア第2局では、開始手順を含めて251手目の`10i10h`と261手目の`6i6h`で、第3世代が深さ1の探索を終える前に2万ノードに達した。
この2手には評価値の記録がない。
いずれも合法手であり、対局は第3世代の勝ちで終わったため、規定どおりこのペアも勝敗の集計に含めた。

## 結論

候補の補正前の旧系列（U）から基準の第3世代（G）を引いた棋力差の推定値は+8.7 Eloで、95%信頼区間は0を含み、この条件で優劣を特定できなかった。
