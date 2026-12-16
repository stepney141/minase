# 同じ30本の教師で学んだ旧型と第3世代の構造を比べる（旧型の教師値に後続局面の加重平均を使う場合）

## 目的

v2.6.0の教師ファイル30本を使い、[第1層から直接出力する旧型の評価関数](direct-screlu-historical-width.md)と、第3世代の構造と学習手順で得た評価関数を比べた。
基準のJは、[標準レシピv4](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)で約4周学んだ重みである。
候補のPでは、[同じ対局で1手後から40手後までに記録された探索値](../../adr/use-lookahead-teacher-values.md)を、学習対象の局面で手番を持つ側から見た点数にそろえた。
学習対象の局面自体の探索値は平均に含めず、後続局面の値に減衰率0.9で重みを付けて平均し、教師値とした。
該当する記録がなければ、その局面での探索値を使った。
Pには検証損失が最小だった2周目の重みを使った。

教師の探索値を勝率の対数オッズに換算する際の除数は、Jが679.03、Pが1,007.49である。
評価関数の構造と学習条件が同時に変わるため、この対局だけで構造の影響は分からない。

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
`category`が`null`のペアは手数上限で打ち切った局を含むため、集計から除く。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から`category`が`null`のペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-lookahead-vs-jcsa30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-lookahead-vs-jcsa30-v4-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/de2a9143782db8935bfa7becc1f55385e0c0018586bb676d5474bc2c939455ad.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/nnue-archive-lookahead-vs-jcsa30-v4-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、重みファイルの形式に応じて、それぞれの評価関数を読み込んだ。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 旧型、後続40手以内の加重平均、換算尺度1,007.49（P） | `de2a9143782db8935bfa7becc1f55385e0c0018586bb676d5474bc2c939455ad` |
| 基準 | 第3世代の構造、標準レシピv4、換算尺度679.03（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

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
| 候補の成績 | 197勝199敗2分、得点率49.75% |
| ペンタノミアル度数 | `[37, 1, 124, 1, 36]` |
| 棋力差と95%信頼区間 | −1.7 Elo（−31.2〜+27.6 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（同時に進めた分を重複して数えない） | 1,050.8秒 |

集計から除いたペアでは、1局が4,096手で打ち切りになり、もう1局は候補が負けた。
打ち切りの影響を調べるため、破棄したペアも含めて集計し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は49.50%、勝ちとしたときは49.75%だった。

## 結論

基準のJに対する候補のPの棋力差は−1.7 Eloだった。
95%信頼区間が0を含むため、この条件ではどちらが強いか判別できなかった。
