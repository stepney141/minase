# 評価値を約11点下げた第3世代を旧系列の補正版と比べる

## 目的

旧系列の評価関数で[学習後に序中盤の駒位置表を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)を候補のCとする。
基準のGM11は、[当時の第3世代](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)の最終層の定数項だけを変えた重みである。
[元の第3世代と補正版の対局](direct-screlu-corrected-vs-gen3-nodes20000.md)と同じ200種類の開始手順を使い、補正版への得点率が変わるかを調べた。

第3世代の評価値は[重みを整数に変換したとき](direct-screlu-gen3-validation.md)に、検証用の129,181局面で手番側から見て平均10.51点高くなった。
GM11では、出力を11で割る前に足す定数を224から103に下げた。定数の差は121で、除数の11倍である。割り算の結果を0に向かって切り捨てるため、評価値が上下限に達しない局面では10点か11点下がる。
探索係数は両者とも[第3世代向けに調整した値](direct-screlu-tuning-transfer.md)にそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットから最大4並列でオフラインビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs` の記録のうち、2局とも終局したペア（`.category != null`）に限って候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/gen3-corrected-vs-output-minus11-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-corrected-vs-output-minus11-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/gen3-offset/6e5d11c5ffe71e65e4a88c5c873a68823156a8fabd6d792779a9012d2fa295d0.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-corrected-vs-output-minus11-nodes20000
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
| 基準 | 第3世代の出力を約11点下げた重み（GM11） | `6e5d11c5ffe71e65e4a88c5c873a68823156a8fabd6d792779a9012d2fa295d0` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には論理CPU 12〜18を割り当て、同時に最大7局を進めた。
ほかの測定と並行したため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペア、計400局を指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
同じ開始手順から指した2局の結果には相関があり得るため、ペアの平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補が強いことを示す。
表のペンタノミアル度数は、候補の2局の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 224勝175敗1分、得点率56.13% |
| ペンタノミアル度数 | `[34, 0, 107, 1, 58]` |
| 棋力差と95%信頼区間 | +42.8 Elo（+10.4〜+75.9 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 801.6秒 |

## 結論

GM11を基準にすると、Cの棋力差は+42.8 Eloと推定された。
95%信頼区間の下限も0を上回り、この条件では補正版のCが強かった。
GM11のCに対する得点率は43.88%で、元の第3世代の39.13%を上回った。ただし、同じ開始手順ごとに得点を対応付けると、4.75パーセントポイントの差に対する個別の95%信頼区間は−1.93〜+11.43ポイントで、0を含んだ。
