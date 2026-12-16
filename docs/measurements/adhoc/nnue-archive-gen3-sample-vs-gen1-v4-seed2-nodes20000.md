# 教師43本を使った第1世代と第3世代の比較（第1世代側の乱数の種は2）

## 目的

[第1世代側の乱数の種を1とした対局](nnue-archive-gen3-sample-vs-gen1-v4-nodes20000.md)に続き、第1世代側の種を2に替えて調べた。
基準は[第1世代の教師43本で学んだ重み](nnue-archive-gen1-four-vs-two-epochs-seed2-nodes20000.md)（Y2）、候補は[第3世代の教師129本の先頭から3本ごとに1本ずつ選んだ43本](direct-screlu-approach-loss.md)で学んだ重み（QA）とした。
いずれも[標準レシピv4](../../guides/nnue-training.md#標準レシピ)で約4周学んだ。
教師の評価値を733.12で割って勝率の対数オッズに直し、勝率の二乗誤差を損失関数に使った。

Y2は94,685,720局面で23,120回、QAは104,446,839局面で25,496回、重みを更新した。
学習時の乱数の種はY2で2、QAで2026120701だった。
探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
新しく対局する手順と、保存済みの対局を集計する手順を示す。
ファイルのパスは測定機でのものである。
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
test ! -e data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-nodes20000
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
Y2には、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのは特徴量名と2つのハッシュで、学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 第3世代の教師43本で学んだ重み（QA） | `5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056` |
| 基準 | 第1世代の教師で学んだ重み（Y2、乱数の種2） | `4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先（`--run-dir`）にある`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
ほかの測定と並行したため、経過時間は探索速度の比較に使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとし、途中の成績にかかわらず200ペアすべてを指した。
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
| 候補の成績 | 353勝43敗4分、得点率88.75% |
| ペンタノミアル度数 | `[2, 0, 39, 4, 155]` |
| 棋力差と95%信頼区間 | +358.8 Elo（+311.5〜+418.8 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器が記録した経過時間 | 670.4秒 |

## 結論

第3世代の教師で学んだQAは第1世代の教師で学んだY2に勝ち越し、棋力差を+358.8 Eloと推定した。
95%信頼区間の下限も0を上回ったが、訓練局面数や更新回数、乱数の種も異なるため、教師の内容だけの効果は分からない。
