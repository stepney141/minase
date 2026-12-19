# nnue-archive-corrected-vs-unadjusted-nodes20000

## 目的

学習を終えた評価関数のうち、序中盤の駒位置表の点数だけを補正すると棋力がどう変わるかを調べた。
両者とも、ニューラルネットワークの第1層から[直接出力を求める旧系列の評価関数](../../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)を使う。
この評価関数は盤上の駒数に応じ、中盤と終盤の駒位置表の点数を補間して出力に加える。

基準のUには、[駒の価値で駒位置表を初期化し直して学習した重み](../nnue-material-linear-init/nnue-material-linear-init-training.md)を使った。
候補のCは、Uに[序中盤の点数の補正](direct-screlu-correction-by-piece.md)を加えたものである。
探索量をそろえるため、両者とも1手の探索を2万ノードまでとした。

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
test ! -e data/matches/nnue-archive-corrected-vs-unadjusted-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 17-19 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-corrected-vs-unadjusted-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 3 \
  elo --pairs 200
dir=data/matches/nnue-archive-corrected-vs-unadjusted-nodes20000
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
| 候補 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 補正前の旧系列（U） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
これらの設定は対局の保存先にある`manifest.json`で確認した。
相手の手番中の先読みと投了は無効にし、手数の上限に達しない限り規則上の終局まで指した。

## 環境

2026年12月16日にIntel(R) Core(TM) Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には17〜19番のコアを使い、同時に最大3局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。
得点分布を示すペンタノミアル度数には2局の合計得点を使う。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の成績 | 272勝123敗3分、得点率68.72% |
| ペンタノミアル度数 | `[13, 0, 97, 3, 86]` |
| 棋力差と95%信頼区間 | +136.7 Elo（+104.1〜+171.8 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間（並列分は重複せず） | 1,770.4秒 |

対局記録の第24ペアでは、第1局は候補が勝ち、第2局は4,096手に達して打ち切った。
このため両局を集計から除いた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は68.63%、勝ちとしたときは68.88%だった。

## 結論

1手2万ノードの条件では、序中盤の点数だけを補正したCが補正前の旧系列（U）に勝ち越した。
推定差は+136.7 Eloで、95%信頼区間は+104.1〜+171.8 Eloだった。
打ち切った局の扱いを変えてもCの勝ち越しは変わらなかった。
