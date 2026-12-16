# 学習率を下げ切るまでの2周と4周の比較（学習時の乱数の種が2の場合）

## 目的

第1世代の教師データ43本で学習率を下げる期間を[2周から4周に延ばした比較](nnue-archive-gen1-four-vs-two-epochs-seed1-nodes20000.md)を、学習時の乱数の種を1から2に替えて繰り返した。
前回の基準のE2に対応する重みをE22、候補のYに対応する重みをY2と呼ぶ。
E22では11,560回、Y2では23,120回の更新で学習率を初期値の2.7%まで下げた。
両者とも[同じ学習器](../nnue-decay-to-end/nnue-decay-to-end-gen1-training.md)で学んだ最後の重みを使った。

乱数の種を替えても棋力差の符号が同じかを調べた。
種によるばらつきの大きさを2回の測定だけから精度よく推定することはできない。

訓練用の94,685,720局面を1回の更新で使う16,384局面で割り、端数を切り捨てると5,779回になる。
学習器はその半分を切り上げた2,890回を単位とするため、ここでは5,780回の更新を約1周と数えた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
以下に示すパスは測定機でのものである。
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
test ! -e data/matches/nnue-archive-gen1-four-vs-two-epochs-seed2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 4-9 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen1-four-vs-two-epochs-seed2-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/f157d35473460d409511643012f1d21e5a6bd92f3c43c9b04406f180a7b00917.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen1-four-vs-two-epochs-seed2-nodes20000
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
Y2とE22には、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのは特徴量名と2つのハッシュで、学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 4周で下限に達した重み（Y2） | `4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927` |
| 基準 | 2周で下限に達した重み（E22） | `f157d35473460d409511643012f1d21e5a6bd92f3c43c9b04406f180a7b00917` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には4〜9番のコアを使い、同時に最大6局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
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
| 候補の成績 | 177勝204敗19分、得点率46.63% |
| ペンタノミアル度数 | `[46, 11, 101, 8, 34]` |
| 棋力差と95%信頼区間 | −23.5 Elo（−55.1〜+7.7 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 805.3秒 |

## 結論

2周で学んだE22に対する4周で学んだY2の棋力差は−23.5 Eloと推定され、乱数の種を1としたときの+3.5 Eloとは符号が異なった。
どちらも95%信頼区間は0を含み、2周と4周の優劣は確認できなかった。
