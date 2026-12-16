# 第3世代の出力の除数を11から8に替えたときの旧系列の補正版との棋力差

## 目的

第3世代の探索時の評価値を拡大すると、[旧系列の補正版との対局](direct-screlu-corrected-vs-gen3-nodes20000.md)で成績が変わるかを調べた。
候補には、旧系列の補正版Cを使った。
Cは、[序中盤の駒位置の点数を補正した重み](direct-screlu-correction-by-piece.md)である。

[第3世代の評価関数](direct-screlu-generation-matches.md)は、最終層の整数出力を11で割り、0に向かって小数部分を切り捨て、−28,999〜+28,999の範囲に収める。
この除数だけを8にした重みをG8とした。
学習した係数は変わらず、探索に渡す評価値の大きさは、端数処理と上限の影響を除いて11/8倍になる。
基準にはこのG8を使い、元の第3世代に対するCの対局と開始手順をそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`があるリポジトリのルートで実行する。
別の環境で実行する場合は実行ファイルのパスを替え、`EvalFile`に「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器にはminase 3.4.0の`match run`を使った。
この実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定のコミットから両者のエンジンをオフラインでビルドする。ここではビルドを最大4並列で行った。
測定機専用のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、既存の記録を上書きしないように`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、冒頭の`set -euo pipefail`を実行してから`dir=`の行以降を実行する。
`category`が`null`のペアは手数上限で打ち切った局を含むため、集計から除く。
`jq`で`summary.json`の実経過時間を秒に換算し、有効なペアでの候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-corrected-vs-gen3-divisor8-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-corrected-vs-gen3-divisor8-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/2c60bfc9f77c1b637a2406a6764a5725a940e44b38b922af502535b135058548.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/nnue-archive-corrected-vs-gen3-divisor8-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、旧系列の補正版と第3世代でそれぞれの重みファイルの形式に応じた評価関数を使った。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 除数8（G8） | `2c60bfc9f77c1b637a2406a6764a5725a940e44b38b922af502535b135058548` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
設定は`--run-dir`で指定したディレクトリの`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、ペアごとに初期局面から無作為に8〜12手進めた。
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
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 251勝148敗1分、得点率62.88% |
| ペンタノミアル度数 | `[26, 1, 95, 0, 78]` |
| 棋力差と95%信頼区間 | +91.5 Elo（+57.5〜+127.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間 | 1,136.8秒 |

第196ペア第2局で、基準のG8は開始手順を含めて319手目に`11i11h`を指した。
このときは深さ1の探索を終える前に2万ノードに達したため、その深さでの評価値がない。
この対局も終局まで指し、勝敗の集計に含めた。

## 結論

基準のG8に対する候補のCの棋力差は+91.5 Eloと推定された。
95%信頼区間の下限は0を上回り、除数を8に替えた第3世代にも旧系列の補正版が勝ち越した。
