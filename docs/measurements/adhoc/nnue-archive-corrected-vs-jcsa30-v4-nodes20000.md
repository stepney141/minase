# nnue-archive-corrected-vs-jcsa30-v4-nodes20000

## 目的

同じ教師ファイル30本で学習した評価関数を比べ、教師の違いを除いても旧系列の補正版が勝ち越すかを調べた。
v2.6.0の学習にも用いたこの30本は、日本中将棋連盟式の規則セット`JCSA`で生成した。

旧系列と第3世代では、[ニューラルネットワークの第1層の出力を評価値に変える方法](../../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)が異なる。
旧系列では第1層から直接出力を求め、盤上の駒数に応じて中盤と終盤の駒位置表の点数を補間する。
候補のCでは、[駒の価値で駒位置表を初期化し直して学習した重み](../nnue-material-linear-init/nnue-material-linear-init-training.md)に、[序中盤の点数の補正](direct-screlu-correction-by-piece.md)を加えた。
基準のJでは、第3世代と同じく全結合層を重ねた`LayerStack`を用いた。
Jは[標準レシピv4](../../guides/nnue-training.md)で[教師30本を約4周学んだ](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)時点の重みで、更新回数は19,400回である。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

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
test ! -e data/matches/nnue-archive-corrected-vs-jcsa30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 15-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-corrected-vs-jcsa30-v4-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 4 \
  elo --pairs 200
dir=data/matches/nnue-archive-corrected-vs-jcsa30-v4-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、読み込む評価関数のファイルだけを替えた。
エンジンはファイルの形式に応じて直接出力型と`LayerStack`を切り替える。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 教師30本で学んだ評価関数（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
これらの設定は対局の保存先にある`manifest.json`で確認した。
相手の手番中の先読みと投了は無効にし、手数の上限に達しない限り規則上の終局まで指した。

## 環境

2026年12月16日にIntel(R) Core(TM) Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には15〜18番のコアを使い、同時に最大4局を進めた。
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
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 256勝141敗3分、得点率64.38% |
| ペンタノミアル度数 | `[17, 1, 106, 2, 74]` |
| 棋力差と95%信頼区間 | +102.8 Elo（+71.3〜+136.0 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間（並列分は重複せず） | 1,454.3秒 |

## 結論

教師ファイルを30本にそろえた条件でも、補正版のCが標準レシピv4で学んだJに勝ち越した。
推定差は+102.8 Eloで、95%信頼区間は+71.3〜+136.0 Eloだった。
両者は評価関数の構造、学習手順、学習後の補正の有無が異なるため、この比較から標準レシピv4単独の効果は分からない。
