# 同じ教師で学んだ2つの評価関数の対局（旧型では龍馬だけを升ごとに補正）

## 目的

[直接出力を使う旧型の評価関数](direct-screlu-square-correction.md)の序中盤用の駒位置表で、駒種ごとに一定だった補正量を升ごとに変えると、[飛車か角行が働かない局](direct-screlu-square-activity.md)が増えた。
そこで、升ごとに補正する駒種を替えて対局した。ここでは勝敗を報告し、飛車や角行の働きは複数の条件を合わせて別に分析する。
候補のF2では、補正対象の21駒種すべてに、駒種ごとに求めた平均値を加えた。
さらに、龍馬にだけ各升の補正量から平均値を引いた差も加えた。
基準のJは、第3世代と同じ構造の評価関数である。旧型と同じ教師ファイル30本を使い、標準レシピv4で学習した。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は、指定したコミットから両エンジンをオフラインで最大4並列でビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは先頭から実行する。`test ! -e`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-residual-groups-2-vs-jcsa30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-residual-groups-2-vs-jcsa30-v4-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/activity-residuals/out/c907333fc0bbe971a5597b2e70c0ae54e56ab11a8754eabf1e67bfcf829b4a53.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 10 \
  elo --pairs 200
dir=data/matches/direct-screlu-residual-groups-2-vs-jcsa30-v4-nodes20000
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
| 候補 | 龍馬だけに升ごとの点差を加えた旧型（F2） | `c907333fc0bbe971a5597b2e70c0ae54e56ab11a8754eabf1e67bfcf829b4a53` |
| 基準 | 教師30本で学習した第3世代と同じ構造の評価関数（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
投了と相手の手番中の先読みを無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は`--run-dir`で指定した保存先の`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを使い、同時に最大10局を進めた。
ほかの測定と並行したため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
ペアごとの平均得点から[得点率と95%信頼区間](../../guides/sprt-reference.md#固定局数eloの推定)を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。
表のペンタノミアル度数は2局の合計得点の分布を表す。候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効197（394局）、破棄3 |
| 候補の成績 | 219勝175敗0分、得点率55.58% |
| ペンタノミアル度数 | `[33, 0, 109, 0, 55]` |
| 棋力差と95%信頼区間 | +39.0 Elo（+6.8〜+71.8 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（同時進行した時間は重複して数えない） | 554.5秒 |

第20ペア第1局で、候補は開始手順を含む317手目に、深さ1の探索を終える前に2万ノードに達した。
この手の評価値は記録されなかったが、返した`6i6h`は合法手で、対局はそのまま進んだ。
このペアは有効で、候補の2敗として集計した。

破棄した3ペアでは3局を4,096手で打ち切り、残る3局は候補の2勝1敗0分だった。
打ち切りの影響を見るため、破棄したペアを含めて得点率を計算し直した。
打ち切った3局をすべて候補の負けとしたときの全400局の得点率は55.25%、すべて勝ちとしたときは56.00%だった。

## 結論

基準のJに対する候補のF2の棋力差は+39.0 Eloと推定された。
95%信頼区間の下限も0を上回った。
打ち切った局をすべてF2の負けとしても、全400局での得点率は50%を上回った。
