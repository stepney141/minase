# 第3世代の教師で学習した重みを比べる（標準レシピv3の規則を使った重みと補正版の対局、乱数の種1）

## 目的

第3世代の教師で、標準レシピv3と同じように学習率を下げた。早期終了の規則に従って選んだ重みを旧系列の補正版と対局させた。
[学習率の下げ方と重みの選び方の比較](direct-screlu-gen3-schedules.md)では、[第3世代の評価関数](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)と同じ129ファイルを教師データに使った。
[標準レシピv3](../../adr/archive/select-the-nnue-checkpoint-on-held-out-games.md)に合わせた長期の設定では、390,656回の更新で学習率を初期値の2.7%まで下げる。
早期終了の規則では、9,565回更新するごとに検証し、検証損失が2回続けて最小値を更新しなければ学習を終える。
実際には76,520回の更新を終えてから、途中で保存した重みにこの規則を適用した。

重みの名前にあるSLOWは長期を表す。直後の数字は学習時の乱数の種、Bの後の数字は9,565回の更新を1区間としたときの区間番号である。
候補のSLOW1B3は、乱数の種を1として長期の設定で28,695回更新した時点の重みである。
基準のCは旧系列の評価関数で[学習後に序中盤の駒位置表を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)である。
種1では5区間目に早期終了の条件を満たしたため、そこまでの検証損失が最小だった3区間目のSLOW1B3を選んだ。

学習時に保存した重みを、対局エンジンが読み込めるよう[整数に変換した](direct-screlu-gen3-schedules.md#重みの照合値)。
評価関数の差を調べるため、探索の仕方を決める係数は両者とも第3世代向けに調整した値にそろえた。
探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある元のリポジトリのルートで実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器にはminase 3.4.0を使った。両者のエンジンを起動し、対局を進めて結果を集計する。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は、指定のコミットから両者のエンジンをオフラインで最大4並列でビルドする。

測定機では`compute`コマンドでメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、先頭から実行する。
`test`で保存先が未使用であることを確かめ、`match run`の最終出力でペアごとの得点分布、棋力差とその95%信頼区間、異常件数を確認する。

保存済みの対局を集計する場合は、次の手順のうち`dir=`の行から下だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。
対局記録全体を読む2つ目の`jq`は、測定機のメモリ制限の下で実行した。

```bash
set -euo pipefail
test ! -e data/matches/gen3-schedule-slowc-seed1-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-schedule-slowc-seed1-nodes20000 --seed 6831000000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/addbf89bce1901b4401ad2f4e0ab70589b1124498e55857f5681b9b7f4b23f20.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-schedule-slowc-seed1-nodes20000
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
両者の実行ファイルは同一で、SHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 長期・種1・区間3（SLOW1B3） | `addbf89bce1901b4401ad2f4e0ab70589b1124498e55857f5681b9b7f4b23f20` |
| 基準 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
投了と相手の手番中の先読みは無効にし、4,096手に達しない限り規則上の終局まで指した。
コマンドで省略した設定も含め、`--run-dir`で指定した保存先の`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
同時に進める局数の上限は、開始時の空きメモリに応じて決めた。
ほかの測定と並行したため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6831000000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
固定局数で棋力差を推定するため、途中の成績にかかわらず200ペアすべてを指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。

表のペンタノミアル度数は、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 154勝245敗1分、得点率38.63% |
| ペンタノミアル度数 | `[72, 1, 100, 0, 27]` |
| 棋力差と95%信頼区間 | −80.4 Elo（−115.2〜−47.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は1回だけ計上） | 788.9秒 |

## 結論

候補のSLOW1B3は基準のCに負け越した。推定した棋力差は−80.4 Eloで、95%信頼区間の上限も0を下回った。
