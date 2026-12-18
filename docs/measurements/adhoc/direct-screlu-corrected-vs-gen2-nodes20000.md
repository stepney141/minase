# direct-screlu-corrected-vs-gen2-nodes20000

## 目的

[世代間の比較](direct-screlu-generation-matches.md)の一環として、探索速度の影響を抑えて評価関数の差を調べた。
1手に読む局面数を2万ノードにそろえ、補正版を候補、第2世代を基準として両者の棋力を比べた。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
指定のエンジンで基準の重みを読み込めるよう、[世代間の比較の手順](direct-screlu-generation-matches.md#コマンドライン)に従って入力特徴量の名前を`P`から`A`に変更する。
候補には[序中盤の駒位置の点数を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)を指定する。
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
test ! -e data/matches/direct-screlu-corrected-vs-gen2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-corrected-vs-gen2-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/generation-matches/6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 1 \
  elo --pairs 200
dir=data/matches/direct-screlu-corrected-vs-gen2-nodes20000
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
| 候補 | 補正版 | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 第2世代 | `6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月15日から2026年12月16日にかけて、Intel(R) Core(TM) Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には18番のコアを使い、1局ずつ指した。
ほかの測定と並行したため、以下の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
勝敗にかかわらず200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 321勝78敗1分、得点率80.38% |
| ペンタノミアル度数 | `[11, 0, 56, 1, 132]` |
| 棋力差と95%信頼区間 | +244.9 Elo（+203.0〜+294.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の累計経過時間 | 4,924.2秒 |

## 結論

補正版から第2世代を引いた棋力差の推定値は+244.9 Eloで、95%信頼区間の下限も0を上回った。
