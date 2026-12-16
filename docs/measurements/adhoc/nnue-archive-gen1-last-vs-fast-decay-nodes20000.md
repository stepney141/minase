# 第1世代の教師を約4周学んだ時点で各周の端数の扱いが異なる重みを比べる

## 目的

第1世代の教師ファイル43本を約4周学び、学習率を下限まで下げた2通りの重みを比べた。
基準のBには[学習率の減衰期間を短くした実験](nnue-early-stop-diagnosis.md)のうち、約4周で学習率が下限に達する条件B-cos4を使った。
各周の末尾に1回の更新に必要な局面数が残っていなくても、その端数を使って更新した。
通算23,112回の更新を終えたときの重みである。

候補のYでは[端数の局面による更新を除き](../nnue-decay-to-end/nnue-decay-to-end-trainer-check.md)、[標準レシピv4で学び直した](../nnue-decay-to-end/nnue-decay-to-end-gen1-training.md)。
Yは23,120回更新した。Bより8回多く、端数の扱いだけを変えた比較にはなっていない。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`があるリポジトリのルートで実行する。
以下のパスは測定機でのものである。
別の場所で実行する場合は実行ファイルのパスを替え、`EvalFile`に「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器にはminase 3.4.0の`match run`を使った。
この実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定のコミットから両者のエンジンをオフラインでビルドする。ビルドの並列数は最大4とした。
測定機専用のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、既存の記録を上書きしないように`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、冒頭の`set -euo pipefail`を実行してから`dir=`の行以降を実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から`category`が`null`のペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen1-last-vs-fast-decay-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen1-last-vs-fast-decay-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/f7f601d7297b560066b4bf2baf6bbf94285efcea10b4225b5802f27a9318b887.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/9778ab1b552a5cdc051247bd5f5de6d15b979328efe8a2af05f9a3eb1b7a3c7e.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen1-last-vs-fast-decay-nodes20000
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
YとBには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
[ファイルの先頭部分で特徴量名と2つのハッシュを書き換えた](direct-screlu-generation-matches/ages.py)。
学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 端数を除いた標準レシピv4（Y） | `f7f601d7297b560066b4bf2baf6bbf94285efcea10b4225b5802f27a9318b887` |
| 基準 | 端数を含むB-cos4（B） | `9778ab1b552a5cdc051247bd5f5de6d15b979328efe8a2af05f9a3eb1b7a3c7e` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
設定は、対局実行器が`--run-dir`の指定先に記録した`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
先後の差と開始局面の影響を抑えるため、同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
先後の局数をそろえるため、1局でも4,096手で打ち切りになったペアは両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補のほうが強いことを示す。
ペアごとの得点分布を示すペンタノミアル度数は、2局の合計得点を使って求めた。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 188勝197敗13分、得点率48.87% |
| ペンタノミアル度数 | `[38, 5, 116, 8, 32]` |
| 棋力差と95%信頼区間 | −7.9 Elo（−37.3〜+21.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（同時に進めた分を重複して数えない） | 1,098.6秒 |

破棄した1ペアのうち1局は4,096手で打ち切りになり、もう1局は候補が勝った。
打ち切りが得点率に与えうる影響を確かめるため、破棄したペアも含めて集計し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は48.88%、勝ちとしたときは49.13%だった。

## 結論

基準のBに対する候補のYの棋力差は−7.9 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
