# 探索係数をv2.6.0にそろえ、教師43本で第3世代と第1世代を比べる（第1世代の乱数の種は2）

## 目的

候補のQAは、[第3世代の教師ファイル129本から先頭から3本ごとに1本ずつ選んだ43本](direct-screlu-teacher-count.md)で学んだ。
基準のY2は第1世代の教師ファイル43本で学んだ。
[第1世代の乱数の種を1にした対局](nnue-archive-gen3-sample-vs-gen1-v4-legacy-search-nodes20000.md)から、第1世代側の重みだけを替えた。
両者とも標準レシピv4を使った。更新回数はQAが25,496回、Y2が23,120回で、学習時の乱数の種もQAが2026120701、Y2が2と異なる。

学習条件による得点率の差が、両者に共通の探索係数を替えても残るかを調べた。
[第3世代用の探索係数での対局](nnue-archive-gen3-sample-vs-gen1-v4-seed2-nodes20000.md)と同じ重みと開始手順を使い、両者とも[探索係数83項目](../../plans/archived/direct-screlu-search-coefficients.md)をv2.6.0の値に替えた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある主作業ツリーのルートで実行する。
コマンド中のパスは測定機に合わせてある。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0の`match`コマンドを使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4並列でビルドする。
作業機専用の`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、既存の記録を上書きしないよう、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`set -euo pipefail`の後、`dir=`の行以降だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-legacy-search-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-legacy-search-nodes20000 --seed 6813004000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056.bin" \
  --baseline commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen3-sample-vs-gen1-v4-seed2-legacy-search-nodes20000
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

両者とも探索係数83項目をv2.6.0の値にしたコミット`9275575114332847564f57fbd2fe643dfe6b61b5`を使い、評価関数の重みだけを替えた。
Y2には、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのは特徴量名と2つのハッシュで、学習で得た数値は変えていない。
QAは初めからこの版が読み込める形式だったので、[保存した重み](direct-screlu-archived-recipes/weights.json)をそのまま使った。
両エンジンの実行ファイルのSHA-256は`ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 第3世代の教師43本（QA） | `5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056` |
| 基準 | 第1世代の教師43本、種2（Y2） | `4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表の容量を指定する`USI_Hash`は256 MiBとした。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
ペアごとの平均得点から得点率と95%信頼区間を求め、得点率と区間の両端を[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。
得点分布を示すペンタノミアル度数には2局の合計得点を使う。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 341勝48敗11分、得点率86.63% |
| ペンタノミアル度数 | `[1, 0, 46, 11, 142]` |
| 棋力差と95%信頼区間 | +324.5 Elo（+282.8〜+375.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は重複を除く） | 602.2秒 |

開始手順を含めて数えると、第24ペア第1局で基準が406手目に指した`8c9c`は、2万ノードより先に深さの上限の256手に達した。
この対局も勝敗の集計に含めた。

同じ数え方で、基準は次の3手で深さ1の探索を終える前に2万ノードに達した。
第107ペア第2局の101手目`11i11h`、第199ペア第2局の83手目`12i12h`と85手目`9i9h`である。
これらの手には深さ1での評価値がない。いずれの対局も終局まで指し、勝敗の集計に含めた。

## 結論

QAの棋力はY2に対して+324.5 Eloと推定され、95%信頼区間の下限も0を上回った。
